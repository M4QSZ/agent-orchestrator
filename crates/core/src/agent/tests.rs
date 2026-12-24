//! Pruebas unitarias del parser de uso, etiquetas de actividad y errores de herramientas.

use chrono::Utc;

use super::activity::compact_path_for_summary;
use super::*;

fn usage_of(kind: AgentKind, line: &str) -> Option<(u64, u64, u64, u64, Option<f64>)> {
    parse_stream_json_line(AgentId::new(), kind, line, Utc::now())?
        .into_iter()
        .find_map(|e| match e {
            AgentEvent::Usage {
                input_tokens,
                output_tokens,
                cache_tokens,
                thinking_tokens,
                cost_usd,
                ..
            } => Some((
                input_tokens,
                output_tokens,
                cache_tokens,
                thinking_tokens,
                cost_usd,
            )),
            _ => None,
        })
}

#[test]
fn extracts_usage_for_all_three_clis() {
    let agy = r#"{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","usage":{"input_tokens":18166,"output_tokens":105,"thinking_tokens":98,"cache_read_tokens":0,"total_tokens":18271}}}"#;
    assert_eq!(
        usage_of(AgentKind::Antigravity, agy),
        Some((18166, 105, 0, 98, None))
    );

    let claude = r#"{"type":"result","is_error":false,"total_cost_usd":0.0123,"usage":{"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":300,"cache_creation_input_tokens":40}}"#;
    assert_eq!(
        usage_of(AgentKind::ClaudeCode, claude),
        Some((10, 20, 340, 0, Some(0.0123)))
    );

    let codex = r#"{"type":"turn.completed","usage":{"input_tokens":5,"cached_input_tokens":2,"output_tokens":7,"reasoning_output_tokens":3}}"#;
    assert_eq!(
        usage_of(AgentKind::CodexCli, codex),
        Some((5, 7, 2, 3, None))
    );
}

#[test]
fn extracts_claude_rate_limit_quota() {
    let line = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","rateLimitType":"five_hour","resetsAt":1800000000}}"#;
    let evs =
        parse_stream_json_line(AgentId::new(), AgentKind::ClaudeCode, line, Utc::now()).unwrap();
    assert!(matches!(&evs[0], AgentEvent::Quota { summary, .. } if summary.contains("five hour")));
}

#[test]
fn captures_session_ids_and_deduplicates_claude_deltas() {
    let aid = AgentId::new();
    let mut st = StreamParseState::default();
    let sys = r#"{"type":"system","subtype":"init","session_id":"sess-123","model":"claude-opus-5-5"}"#;
    let evs =
        parse_stream_json_line_with_state(aid, AgentKind::ClaudeCode, sys, Utc::now(), &mut st)
            .unwrap();
    assert!(matches!(
        &evs[0],
        AgentEvent::SessionInitialized { session_id, .. } if session_id == "sess-123"
    ));

    let d = r#"{"type":"stream_event","event":{"delta":{"text":"Hola"}}}"#;
    let _ = parse_stream_json_line_with_state(aid, AgentKind::ClaudeCode, d, Utc::now(), &mut st);
    let full = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hola"}]}}"#;
    assert!(
        parse_stream_json_line_with_state(aid, AgentKind::ClaudeCode, full, Utc::now(), &mut st)
            .is_none()
    );

    let codex = r#"{"type":"thread.started","thread_id":"th-999"}"#;
    let cevs = parse_stream_json_line(aid, AgentKind::CodexCli, codex, Utc::now()).unwrap();
    assert!(matches!(
        &cevs[0],
        AgentEvent::SessionInitialized { session_id, .. } if session_id == "th-999"
    ));
}

#[test]
fn parses_opencode_json_stream_and_cost() {
    let aid = AgentId::new();
    let mut st = StreamParseState::default();
    let text_line =
        r#"{"type":"text","sessionID":"ses_abc","part":{"type":"text","text":"Listo"}}"#;
    let evs = parse_stream_json_line_with_state(
        aid,
        AgentKind::OpenCode,
        text_line,
        Utc::now(),
        &mut st,
    )
    .unwrap();
    assert!(matches!(
        &evs[0],
        AgentEvent::SessionInitialized { session_id, .. } if session_id == "ses_abc"
    ));
    assert!(matches!(
        &evs[1],
        AgentEvent::MarkdownDelta { markdown, .. } if markdown.trim() == "Listo"
    ));

    let finish = r#"{"type":"step_finish","sessionID":"ses_abc","part":{"reason":"stop","tokens":{"input":447,"output":96,"reasoning":12,"cache":{"read":100,"write":20}},"cost":0.00074}}"#;
    let fevs = parse_stream_json_line_with_state(
        aid,
        AgentKind::OpenCode,
        finish,
        Utc::now(),
        &mut st,
    )
    .unwrap();
    assert!(matches!(
        &fevs[0],
        AgentEvent::Usage {
            input_tokens: 447,
            output_tokens: 96,
            cache_tokens: 120,
            thinking_tokens: 12,
            ..
        }
    ));
}

#[test]
fn extracts_thinking_and_file_touches_with_diff() {
    let aid = AgentId::new();
    let mut st = StreamParseState::default();

    let think = r#"{"type":"stream_event","event":{"delta":{"thinking":"Revisando app.rs..."}}}"#;
    let tevs = parse_stream_json_line_with_state(
        aid,
        AgentKind::ClaudeCode,
        think,
        Utc::now(),
        &mut st,
    )
    .unwrap();
    assert!(matches!(
        &tevs[0],
        AgentEvent::ThinkingDelta { thought, .. } if thought.contains("Revisando")
    ));

    let edit = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":{"file_path":"src/main.rs","old_string":"let x = 1;","new_string":"let x = 2;"}}]}}"#;
    let eevs = parse_stream_json_line_with_state(
        aid,
        AgentKind::ClaudeCode,
        edit,
        Utc::now(),
        &mut st,
    )
    .unwrap();
    assert!(eevs.iter().any(|e| matches!(
        e,
        AgentEvent::FileTouched { path, modified: true, snippet: Some(sn), .. }
        if path == "src/main.rs" && sn.contains("- let x = 1;") && sn.contains("+ let x = 2;")
    )));

    let codex_chg = r#"{"type":"item.completed","item":{"type":"file_change","changes":[{"path":"crates/ui/src/app.rs","kind":"update"}]}}"#;
    let cevs = parse_stream_json_line_with_state(
        aid,
        AgentKind::CodexCli,
        codex_chg,
        Utc::now(),
        &mut st,
    )
    .unwrap();
    assert!(cevs.iter().any(|e| matches!(
        e,
        AgentEvent::FileTouched { path, modified: true, .. } if path == "crates/ui/src/app.rs"
    )));
}

#[test]
fn translates_tools_and_extracts_json_arguments() {
    assert_eq!(
        friendly_activity("Bash", r#"{"command":"cargo check"}"#),
        "Ejecutando · cargo check"
    );
    assert_eq!(
        friendly_activity("Read", "src/main.rs"),
        "Analizando · src/main.rs"
    );
    assert_eq!(
        friendly_activity("Paso", "call_mcp_tool (ACTIVE)"),
        "Herramienta · herramienta MCP"
    );
    assert_eq!(
        friendly_activity("manage_task", "manage_task (ACTIVE)"),
        "Tarea · estado de proceso"
    );
    assert_eq!(
        friendly_activity(
            "roblox-studio/list_roblox_studios",
            "roblox-studio/list_roblox_studios"
        ),
        "Roblox · roblox-studio/list_roblox_studios"
    );
}

#[test]
fn compact_path_preserves_filename_tail() {
    let long = r"C:\Users\demo\projects\workspace\agent-orchestrator\crates\runtime\src\workspace_state.rs";
    let out = compact_path_for_summary(long);
    assert!(out.ends_with("workspace_state.rs"), "got {out}");
    assert!(out.contains("src/workspace_state.rs"), "got {out}");
}

const BLOCKED: &str = "MCP tool call requires approval, but approval policy is never";

fn failures(kind: AgentKind, lines: &[&str]) -> Vec<(String, String, String, String)> {
    let mut state = StreamParseState::default();
    let id = AgentId::new();
    lines
        .iter()
        .flat_map(|l| {
            parse_stream_json_line_with_state(id, kind, l, Utc::now(), &mut state)
                .unwrap_or_default()
        })
        .filter_map(|e| match e {
            AgentEvent::ToolFailed {
                server,
                tool,
                arguments,
                message,
                ..
            } => Some((server, tool, arguments, message)),
            _ => None,
        })
        .collect()
}

#[test]
fn codex_mcp_transport_and_empty_error_results_are_reported_once() {
    let transport = r#"{"type":"item.completed","item":{"type":"mcp_tool_call","server":"cua_repl","tool":"js","arguments":{"test_marker":"QA"},"result":null,"error":{"message":"tool call failed\nCaused by: Transport closed"},"status":"failed"}}"#;
    let got = failures(AgentKind::CodexCli, &[transport]);
    assert_eq!(got.len(), 1);
    assert_eq!((&*got[0].0, &*got[0].1), ("cua_repl", "js"));
    assert!(got[0].3.ends_with("Transport closed"));
    let empty = r#"{"type":"item.completed","item":{"type":"mcp_tool_call","server":"example","tool":"read","result":{"isError":true,"content":[]},"status":"completed"}}"#;
    assert_eq!(failures(AgentKind::CodexCli, &[empty]).len(), 1);
}

#[test]
fn codex_blocked_delegation_keeps_exact_error() {
    let line = format!(
        r#"{{"type":"item.completed","item":{{"id":"item_3","type":"mcp_tool_call","server":"cockpit","tool":"cockpit_delegate_agent","arguments":{{"model":"gemini-4-hydrogen-medium","task":"hola"}},"result":null,"error":{{"message":"{BLOCKED}"}},"status":"failed"}}}}"#
    );
    let got = failures(AgentKind::CodexCli, &[&line]);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, "cockpit");
    assert_eq!(got[0].1, "cockpit_delegate_agent");
    assert!(got[0].2.contains("hydrogen"));
    assert_eq!(got[0].3, BLOCKED);
    let ok = r#"{"type":"item.completed","item":{"type":"mcp_tool_call","server":"cockpit","tool":"cockpit_app_status","arguments":{},"result":{"content":[{"type":"text","text":"ok"}]},"status":"completed"}}"#;
    assert!(failures(AgentKind::CodexCli, &[ok]).is_empty());
}

#[test]
fn claude_failed_tool_result_is_labelled_with_its_tool() {
    let use_line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"mcp__supabase__execute_sql","input":{"query":"select 1"}}]}}"#;
    let result_line = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","is_error":true,"content":[{"type":"text","text":"Unauthorized: invalid access token"}]}]}}"#;
    let got = failures(AgentKind::ClaudeCode, &[use_line, result_line]);
    assert_eq!(
        got,
        vec![(
            "supabase".into(),
            "execute_sql".into(),
            r#"{"query":"select 1"}"#.into(),
            "Unauthorized: invalid access token".into()
        )]
    );
}

#[test]
fn agy_failed_call_mcp_tool_unwraps_inner_server_and_tool() {
    let err_line = r#"{"event":"step_update","step_update":{"step_index":9,"state":"ERROR","step_type":"tool","tool_name":"call_mcp_tool","tool_info":{"name":"call_mcp_tool","parameters":{"ServerName":"cockpit","ToolName":"cockpit_delegate_agent","Arguments":{"task":"audit"}},"error":{"message":"[Subagente: Antigravity] Timeout tras 150s"}}}}"#;
    let got = failures(AgentKind::Antigravity, &[err_line]);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, "cockpit");
    assert_eq!(got[0].1, "cockpit_delegate_agent");
    assert!(got[0].3.contains("Timeout tras 150s"));
}

#[test]
fn antigravity_step_update_tool_and_denied_actions_are_parsed() {
    let active_tool = r#"{"event":"step_update","step_update":{"conversation_id":"c1","step_index":4,"state":"ACTIVE","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"git grep approval policy"}}}}"#;
    let done_tool = r#"{"event":"step_update","step_update":{"conversation_id":"c1","step_index":4,"state":"DONE","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"git grep approval policy"}}}}"#;
    let mut st = StreamParseState::default();
    let id = AgentId::new();
    let evs = parse_stream_json_line_with_state(
        id,
        AgentKind::Antigravity,
        active_tool,
        Utc::now(),
        &mut st,
    )
    .unwrap();
    assert!(evs.iter().any(|e| matches!(
        e,
        AgentEvent::ToolActivity { tool_name, summary, .. }
        if tool_name == "run_command" && summary.contains("git grep")
    )));
    let dup = parse_stream_json_line_with_state(
        id,
        AgentKind::Antigravity,
        done_tool,
        Utc::now(),
        &mut st,
    );
    assert!(
        dup.is_none()
            || !dup
                .unwrap()
                .iter()
                .any(|e| matches!(e, AgentEvent::ToolActivity { .. })),
        "ACTIVE+DONE for same step_index must not duplicate ToolActivity"
    );

    let err_tool = r#"{"event":"step_update","step_update":{"conversation_id":"c1","step_index":5,"state":"ERROR","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"echo hi"},"error":{"type":"TOOL_ERROR","message":"user denied permission"}}}}"#;
    let got = failures(AgentKind::Antigravity, &[err_tool]);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, "agy");
    assert_eq!(got[0].1, "run_command");
    assert_eq!(got[0].3, "user denied permission");

    let denied_res = r#"{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"","usage":{"input_tokens":100,"output_tokens":20},"denied_actions":[{"action":"command","display_name":"Bash"}]}}"#;
    let mut st2 = StreamParseState::default();
    let revs = parse_stream_json_line_with_state(
        id,
        AgentKind::Antigravity,
        denied_res,
        Utc::now(),
        &mut st2,
    )
    .unwrap();
    assert!(revs
        .iter()
        .any(|e| matches!(e, AgentEvent::Error { message, .. } if message.contains("Bash"))));
}

#[test]
fn codex_reconnect_keeps_the_original_run_and_partial_answer() {
    let id = AgentId::new();
    let mut state = StreamParseState::default();
    let mut parse = |line| {
        parse_stream_json_line_with_state(id, AgentKind::CodexCli, line, Utc::now(), &mut state)
            .unwrap()
    };
    parse(r#"{"type":"item.completed","item":{"type":"agent_message","text":"Revisando."}}"#);
    for line in [
        r#"{"type":"error","message":"Reconnecting... 2/5 (stream disconnected before completion: IO error: received fatal alert: BadRecordMac)"}"#,
        r#"{"type":"error","error":{"message":"Reconnecting... 5/5"}}"#,
    ] {
        let events = parse(line);
        assert!(matches!(events.as_slice(),
            [AgentEvent::StatusChanged { agent_id, status, reason: Some(reason), .. }]
                if *agent_id == id && status.is_active() && reason.starts_with("Reconnecting")
        ));
    }
    let answer =
        parse(r#"{"type":"item.completed","item":{"type":"agent_message","text":"Listo."}}"#);
    assert!(matches!(answer.as_slice(),
        [AgentEvent::MarkdownDelta { agent_id, markdown, .. }]
            if *agent_id == id && markdown == "\nListo.\n"
    ));
}

#[test]
fn codex_reconnect_does_not_mask_terminal_errors() {
    for (kind, message) in [
        ("turn.failed", "Reconnecting... 5/5"),
        ("error", "stream disconnected before completion"),
        ("error", "Reconnecting... failed"),
        ("error", "Reconnecting... 6/5"),
        ("error", "Reconnecting... 0/0"),
    ] {
        let line = serde_json::json!({"type":kind,"message":message}).to_string();
        let events =
            parse_stream_json_line(AgentId::new(), AgentKind::CodexCli, &line, Utc::now()).unwrap();
        assert!(matches!(events.as_slice(),
            [AgentEvent::Error { message: error, .. }] if error == message
        ));
    }
}

#[test]
fn codex_separates_progress_from_answers_and_filters_control_records() {
    let id = AgentId::new();
    let mut state = StreamParseState::default();
    let mut markdown = String::new();
    for line in [
        r#"{"type":"item.completed","item":{"type":"agent_message","phase":"commentary","text":"Verificando."}}"#,
        r#"{"type":"message","role":"tool","text":"internal log"}"#,
        r#"{"type":"item.completed","item":{"type":"agent_message","text":"::browser-complete{title=done}"}}"#,
        r#"{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Listo."}]}"#,
    ] {
        let events = parse_stream_json_line_with_state(id, AgentKind::CodexCli, line, Utc::now(), &mut state);
        for event in events.unwrap_or_default() {
            if let AgentEvent::MarkdownDelta { markdown: delta, .. } = event {
                markdown.push_str(&delta);
            }
        }
    }
    assert_eq!(markdown, "Verificando.\n\nListo.\n");
}

#[test]
fn agy_filters_hallucinated_system_message_blocks_across_stream_chunks() {
    let id = AgentId::new();
    let mut state = StreamParseState::default();
    let mut markdown = String::new();
    for line in [
        r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"\n<SYSTEM_"}}"#,
        r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"MESSAGE>\n[Message] sender=abc/task-674 content=fake\n</SYSTEM_"}}"#,
        r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"MESSAGE>\n<SYSTEM_MESSAGE>\n[Message] second fake\n</SYSTEM_MESSAGE>\n"}}"#,
        r#"{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"agent_response"}}"#,
        r#"{"event":"result","result":{"status":"ok","response":"\n<SYSTEM_MESSAGE>\nfake fallback\n</SYSTEM_MESSAGE>"}}"#,
    ] {
        let events = parse_stream_json_line_with_state(id, AgentKind::Antigravity, line, Utc::now(), &mut state);
        for event in events.unwrap_or_default() {
            if let AgentEvent::MarkdownDelta { markdown: delta, .. } = event {
                markdown.push_str(&delta);
            }
        }
    }
    assert!(markdown.is_empty(), "expected empty markdown, got: {markdown:?}");
}

#[test]
fn agy_preserves_inline_backtick_system_message_and_normal_text() {
    let id = AgentId::new();
    let mut state = StreamParseState::default();
    let mut markdown = String::new();
    for line in [
        r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"system_message","text_delta":"raw system notice"}}"#,
        r#"{"event":"step_update","step_update":{"step_index":2,"state":"ACTIVE","step_type":"agent_response","text_delta":"El filtro oculta `<SYSTEM_MESSAGE>` reales. "}}"#,
        r#"{"event":"step_update","step_update":{"step_index":2,"state":"ACTIVE","step_type":"agent_response","text_delta":"<SYSTEM_MESSAGE>\n[Message] leaked\n</SYSTEM_MESSAGE>\nListo."}}"#,
        r#"{"event":"step_update","step_update":{"step_index":2,"state":"DONE","step_type":"agent_response"}}"#,
    ] {
        let events = parse_stream_json_line_with_state(id, AgentKind::Antigravity, line, Utc::now(), &mut state);
        for event in events.unwrap_or_default() {
            if let AgentEvent::MarkdownDelta { markdown: delta, .. } = event {
                markdown.push_str(&delta);
            }
        }
    }
    assert_eq!(markdown, "El filtro oculta `<SYSTEM_MESSAGE>` reales. Listo.");
    assert_eq!(
        super::strip_system_message_blocks("Antes\n<SYSTEM_MESSAGE>\nx\n</SYSTEM_MESSAGE>\nDespues"),
        "Antes\nDespues"
    );
}

#[test]
fn unwraps_call_mcp_tool_cockpit_execute_and_batch_for_tasks_files_and_subagents() {
    let id = AgentId::new();
    let now = Utc::now();

    // 1. AGY call_mcp_tool -> cockpit_execute (flat {tool, args}) -> cockpit_tasks & fs_patch
    let flat_tasks = serde_json::json!({
        "ServerName": "cockpit",
        "ToolName": "cockpit_execute",
        "Arguments": {
            "tool": "cockpit_tasks",
            "args": {
                "action": "set",
                "title": "Wave 1",
                "tasks": [
                    {"id": "1", "title": "Parse Code Mode", "status": "in_progress"},
                    {"id": "2", "title": "Verify", "status": "pending"}
                ]
            }
        }
    });
    let (plan, replace) = TaskPlan::from_tool_input("call_mcp_tool", &flat_tasks).unwrap();
    assert!(replace);
    assert_eq!(plan.leaf_counts(), (0, 2));
    assert_eq!(plan.active_task_label().as_deref(), Some("Parse Code Mode"));

    // 2. AGY call_mcp_tool -> cockpit_execute (ops:[...]) -> fs_read_range + fs_patch + cockpit_tasks
    let ops_step = serde_json::json!({
        "event": "step_update",
        "step_update": {
            "step_index": 12,
            "state": "ACTIVE",
            "step_type": "tool",
            "tool_name": "call_mcp_tool",
            "tool_info": {
                "name": "call_mcp_tool",
                "parameters": {
                    "ServerName": "cockpit",
                    "ToolName": "cockpit_execute",
                    "Arguments": {
                        "ops": [
                            {"tool": "fs_read_range", "args": {"path": "crates/core/src/lib.rs"}},
                            {"tool": "fs_patch", "args": {"path": "crates/core/src/agent/stream_helpers.rs", "target": "old", "replacement": "new"}},
                            {"tool": "cockpit_tasks", "args": {"action": "complete", "id": "1", "title": "Parse Code Mode"}}
                        ]
                    }
                }
            }
        }
    })
    .to_string();
    let mut st = StreamParseState::default();
    let agy_evs = parse_stream_json_line_with_state(id, AgentKind::Antigravity, &ops_step, now, &mut st)
        .unwrap();
    assert!(agy_evs.iter().any(|e| matches!(
        e,
        AgentEvent::FileTouched { path, modified: true, snippet: Some(sn), .. }
            if path == "crates/core/src/agent/stream_helpers.rs" && sn.contains("- old") && sn.contains("+ new")
    )));
    assert!(agy_evs.iter().any(|e| matches!(
        e,
        AgentEvent::TaskPlanUpdated { plan, replace: false, .. }
            if plan.leaf_counts() == (1, 1)
    )));

    // 3. Codex mcp_tool_call -> cockpit_execute -> cockpit_delegate_agent (subagent summary) & cockpit_batch
    let codex_sub = serde_json::json!({
        "type": "item.completed",
        "item": {
            "type": "mcp_tool_call",
            "server": "cockpit",
            "tool": "cockpit_execute",
            "arguments": {
                "tool": "cockpit_delegate_agent",
                "args": {"role": "Verifier", "model": "gpt-6.2-sol", "task": "Run tests"}
            },
            "status": "completed"
        }
    })
    .to_string();
    let codex_evs = parse_stream_json_line(id, AgentKind::CodexCli, &codex_sub, now).unwrap();
    assert!(codex_evs.iter().any(|e| matches!(
        e,
        AgentEvent::ToolActivity { tool_name, summary, .. }
            if tool_name == "Subagente" && summary.contains("Verifier (gpt-6.2-sol)")
    )));

    let batch_patch = serde_json::json!({
        "steps": [
            {"tool": "fs_patch", "args": {"path": "crates/runtime/src/lib.rs", "target": "a", "replacement": "b"}},
            {"tool": "cockpit_tasks", "args": {"action": "set", "tasks": [{"id": "1", "title": "Batch task", "status": "completed"}]}}
        ]
    });
    let (bp, brep) = TaskPlan::from_tool_input("mcp__cockpit__cockpit_batch", &batch_patch).unwrap();
    assert!(brep);
    assert_eq!(bp.leaf_counts(), (1, 1));
    let codex_batch = serde_json::json!({
        "type": "item.completed",
        "item": {
            "type": "mcp_tool_call",
            "server": "cockpit",
            "tool": "cockpit_batch",
            "arguments": batch_patch,
            "status": "completed"
        }
    })
    .to_string();
    let batch_evs = parse_stream_json_line(id, AgentKind::CodexCli, &codex_batch, now).unwrap();
    assert!(batch_evs.iter().any(|e| matches!(
        e,
        AgentEvent::FileTouched { path, modified: true, .. } if path == "crates/runtime/src/lib.rs"
    )));
}

#[test]
fn codex_recoverable_warnings_stay_active_without_emitting_terminal_error() {
    let id = AgentId::new();
    for line in [
        r#"{"type":"error","message":"Retrying request in 2s","will_retry":true}"#,
        r#"{"type":"error","error":{"message":"Transient upstream glitch","recoverable":true}}"#,
        r#"{"type":"error","message":"Warning: MCP server slack unavailable; continuing"}"#,
        r#"{"type":"error","message":"Rate limit hit, waiting 3s before retry"}"#,
    ] {
        let evs = parse_stream_json_line(id, AgentKind::CodexCli, line, Utc::now()).unwrap();
        assert!(
            matches!(evs.as_slice(), [AgentEvent::StatusChanged { status, .. }] if status.is_active()),
            "expected recoverable StatusChanged for {line}, got {evs:?}"
        );
    }
}
