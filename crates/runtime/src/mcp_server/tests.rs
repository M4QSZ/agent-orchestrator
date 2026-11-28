//! Pruebas unitarias base del servidor MCP stdio y control de herramientas.

use super::*;

#[test]
fn mcp_initialize_and_tool_list_toggle_pc_control() {
    let _guard = compact_status_tests::loop_guard_test_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let init = handle_request(json!(1), "initialize", &json!({}), true);
    assert_eq!(init["result"]["serverInfo"]["name"], "cockpit");

    let with_pc = handle_request(json!(2), "tools/list", &json!({}), true);
    let names_on: Vec<&str> = with_pc["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names_on.contains(&"cockpit_add_connection"));
    assert!(names_on.contains(&"pc_screenshot"));

    let without_pc = handle_request(json!(3), "tools/list", &json!({}), false);
    let names_off: Vec<&str> = without_pc["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names_off.contains(&"cockpit_add_connection"));
    assert!(names_off.contains(&"fs_patch"));
    assert!(!names_off.contains(&"pc_screenshot"));

    let root = std::env::temp_dir().join(format!("cockpitfs-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("demo.txt");
    std::fs::write(&file, "line1\nhello world\nline3\n").unwrap();
    let path_str = file.to_string_lossy().to_string();

    let patched = call_tool(
        "fs_patch",
        &json!({ "path": path_str, "target": "hello world", "replacement": "hello cockpit" }),
        false,
    );
    assert!(patched["isError"].is_null());
    let read = call_tool(
        "fs_read_range",
        &json!({ "path": path_str, "start_line": 2, "end_line": 2 }),
        false,
    );
    assert!(read["content"][0]["text"].as_str().unwrap().contains("2| hello cockpit"));
    let _ = std::fs::remove_dir_all(&root);

    assert!(names_on.contains(&"cockpit_delegate_agent"));
    assert!(names_on.contains(&"cockpit_benchmark_models"));
    assert!(names_on.contains(&"cockpit_app_status"));
    assert!(names_on.contains(&"cockpit_self_rebuild"));
    let status_res = call_tool(
        "cockpit_app_status",
        &json!({ "include_live_usage": false, "detail": true }),
        false,
    );
    let status_txt = status_res["content"][0]["text"].as_str().unwrap();
    assert!(status_txt.contains("ai_routing_guide"));
    assert!(status_txt.contains("architecture_map"));
    assert!(status_txt.contains("subagent_budget_ranking"));
    let bench_status = call_tool("cockpit_benchmark_models", &json!({ "action": "status" }), false);
    assert!(bench_status["content"][0]["text"].as_str().unwrap().contains("subagent_budget_ranking"));
    let depth1 = handle_request_with_depth(json!(4), "tools/list", &json!({}), false, 1);
    let depth1_names: Vec<&str> = depth1["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(!depth1_names.contains(&"cockpit_delegate_agent"));
    let blocked = call_tool_with_depth("cockpit_delegate_agent", &json!({}), false, 1);
    assert_eq!(blocked["isError"], true);
    let (k, m) = parse_delegate_target("antigravity", None).unwrap();
    assert_eq!(k, orchestrator_core::AgentKind::Antigravity);
    assert_eq!(m, "gemini-3.8-flash-medium");
}

#[test]
fn mcp_modes_skeleton_search_and_batch_respect_security_guards() {
    let _guard = compact_status_tests::loop_guard_test_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let full = tool_definitions_for_depth_full(true, 0);
    let code_tools = apply_mcp_mode(full.clone(), "code");
    let code_names: Vec<&str> = code_tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(code_names, vec!["cockpit_tool_search", "cockpit_batch"]);

    let lazy_tools = apply_mcp_mode(full, "lazy");
    assert!(lazy_tools.len() <= 8);
    assert!(lazy_tools.iter().any(|t| t["name"] == "fs_skeleton"));

    let search = call_tool("cockpit_tool_search", &json!({ "query": "skeleton" }), false);
    assert!(search["content"][0]["text"].as_str().unwrap().contains("fs_skeleton"));

    let root = std::env::temp_dir().join(format!("cockpit-batch-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("sample.rs");
    std::fs::write(&file, "use std::io;\n\npub fn alpha() -> i32 {\n    let x = 1;\n    x + 2\n}\n").unwrap();
    let path_str = file.to_string_lossy().to_string();

    let batch = call_tool(
        "cockpit_batch",
        &json!({
            "steps": [
                { "id": "s1", "tool": "fs_skeleton", "args": { "path": path_str } },
                { "id": "s2", "tool": "fs_read_range", "args": { "path": path_str, "start_line": 1, "end_line": 6, "compact": true } }
            ]
        }),
        false,
    );
    assert!(batch["isError"].is_null());
    let txt = batch["content"][0]["text"].as_str().unwrap();
    assert!(txt.contains("pub fn alpha() -> i32"));
    assert!(txt.contains("s2 (fs_read_range)"));

    // pc_run_command_queued inside batch must still fail when allow_pc_control=false.
    let blocked = call_tool(
        "cockpit_batch",
        &json!({
            "steps": [{ "tool": "pc_run_command_queued", "args": { "action": "status" } }]
        }),
        false,
    );
    assert_eq!(blocked["isError"], true);
    let _ = std::fs::remove_dir_all(&root);
}
