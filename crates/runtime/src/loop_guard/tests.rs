//! Pruebas unitarias de `LoopGuard`, `MidStreamGuard`, `ThinkingLoopGuard` y `ConsecutiveFailGuard`.

use super::*;

#[test]
fn detects_repeat_ping_pong_and_error_echo() {
    let mut g = LoopGuard::new();
    assert_eq!(g.record_call("fs_search", "foo", None), GuardVerdict::Ok);
    assert_eq!(g.record_call("fs_search", "foo", None), GuardVerdict::Ok);
    assert!(matches!(g.record_call("fs_search", "foo", None), GuardVerdict::Degraded(_)));

    let mut g2 = LoopGuard::new();
    assert_eq!(g2.record_call("fs_read", "a.rs", None), GuardVerdict::Ok);
    assert_eq!(g2.record_call("fs_search", "x", None), GuardVerdict::Ok);
    assert_eq!(g2.record_call("fs_read", "a.rs", None), GuardVerdict::Ok);
    assert!(matches!(g2.record_call("fs_search", "x", None), GuardVerdict::Tripped(_)));

    let mut g3 = LoopGuard::new();
    assert_eq!(g3.record_call("cmd", "1", Some("error[E0425]")), GuardVerdict::Ok);
    assert_eq!(g3.record_call("cmd", "2", Some("error[E0425]")), GuardVerdict::Ok);
    assert!(matches!(g3.record_call("cmd", "3", Some("error[E0425]")), GuardVerdict::Tripped(_)));

    let mut g4 = LoopGuard::new();
    assert_eq!(g4.record_call("fs_read", "a.rs", None), GuardVerdict::Ok);
    assert_eq!(g4.record_call("fs_patch", "a.rs", None), GuardVerdict::Ok);
    assert_eq!(g4.record_call("cmd", "cargo check", None), GuardVerdict::Ok);
    assert_eq!(g4.record_call("fs_read", "a.rs", None), GuardVerdict::Ok);
    assert_eq!(g4.record_call("fs_patch", "a.rs", None), GuardVerdict::Ok);
    assert!(matches!(g4.record_call("cmd", "cargo check", None), GuardVerdict::Tripped(_)));

    // Healthy alternating read-only fs_tree calls downgrade to Degraded instead of Tripped.
    let mut g5 = LoopGuard::new();
    assert_eq!(g5.record_call("fs_tree", r#"{"path":"dir_a"}"#, None), GuardVerdict::Ok);
    assert_eq!(g5.record_call("fs_tree", r#"{"path":"dir_b"}"#, None), GuardVerdict::Ok);
    assert_eq!(g5.record_call("fs_tree", r#"{"path":"dir_a"}"#, None), GuardVerdict::Ok);
    assert!(matches!(
        g5.record_call("fs_tree", r#"{"path":"dir_b"}"#, None),
        GuardVerdict::Degraded(msg) if msg.contains("Inspección repetida")
    ));
}

#[test]
fn detects_degenerate_stream_triple_repeat() {
    let mut sg = StreamRepetitionGuard::new();
    let chunk = "Este es un bloque repetitivo de salida degenerada que excede ciento veinte caracteres para probar el early abort del stream. ";
    assert!(chunk.len() >= 120);
    assert!(!sg.push_and_check(chunk));
    assert!(!sg.push_and_check(chunk));
    assert!(sg.push_and_check(chunk));
}

#[test]
fn detects_read_thrashing_per_file() {
    let mut g = LoopGuard::new();
    assert_eq!(
        g.record_call("fs_read_range", r#"{"path":"src/app.rs","start_line":1,"end_line":120}"#, None),
        GuardVerdict::Ok
    );
    assert_eq!(
        g.record_call("fs_read_range", r#"{"path":"src/app.rs","start_line":10,"end_line":130}"#, None),
        GuardVerdict::Ok
    );
    assert_eq!(
        g.record_call("fs_read_range", r#"{"path":"src/app.rs","start_line":20,"end_line":140}"#, None),
        GuardVerdict::Ok
    );
    assert!(matches!(
        g.record_call("fs_read_range", r#"{"path":"src\\app.rs","start_line":30,"end_line":150}"#, None),
        GuardVerdict::Degraded(msg) if msg.contains("Read-thrashing")
    ));
    assert_eq!(g.record_call("fs_patch", r#"{"path":"src/app.rs"}"#, None), GuardVerdict::Ok);
    assert_eq!(
        g.record_call("fs_read_range", r#"{"path":"src/app.rs","start_line":40,"end_line":160}"#, None),
        GuardVerdict::Ok
    );
}

#[test]
fn optimal_stop_and_pdr_card_work_cleanly() {
    let mut g = LoopGuard::new();
    g.record_green_verification();
    assert_eq!(g.record_call("fs_patch", "a.rs", None), GuardVerdict::Ok);
    assert!(matches!(
        g.record_call("fs_patch", "b.rs", None),
        GuardVerdict::Degraded(msg) if msg.contains("Optimal-Stop")
    ));
    let card = g.distill_pdr_card("Fix router timeout");
    assert_eq!(card.lines().count(), 5);
    assert!(card.contains("GOAL: Fix router timeout"));
    assert!(card.contains("DEAD_END:"));
}

#[test]
fn detects_line_shifted_error_drift_and_includes_failed_hunk() {
    let mut g = LoopGuard::new();
    assert_eq!(
        g.record_call(
            "fs_patch",
            r#"{"path":"crates/ui/src/app.rs","target":"let x = old_call();"}"#,
            Some("error[E0599]: no method named `old_call`\n --> crates/ui/src/app.rs:410:12")
        ),
        GuardVerdict::Ok
    );
    assert_eq!(
        g.record_call(
            "fs_patch",
            r#"{"path":"crates/ui/src/app.rs","target":"let x = old_call(); // retry"}"#,
            Some("error[E0599]: no method named `old_call`\n --> crates/ui/src/app.rs:412:18")
        ),
        GuardVerdict::Ok
    );
    assert!(matches!(
        g.record_call(
            "fs_patch",
            r#"{"path":"crates/ui/src/app.rs","target":"let x = old_call(); // retry 2"}"#,
            Some("error[E0599]: no method named `old_call`\n --> crates/ui/src/app.rs:419:4")
        ),
        GuardVerdict::Tripped(_)
    ));
    assert_ne!(
        normalize_error_signature("error[E0599]: foo at app.rs:10:1"),
        normalize_error_signature("error[E0308]: foo at app.rs:10:1")
    );
    let card = g.distill_pdr_card("Fix old_call compile error");
    assert_eq!(card.lines().count(), 5);
    assert!(card.contains("let x = old_call(); // retry 2"), "card={card}");
}

#[test]
fn detects_three_cost_anti_patterns_and_mid_stream_unbalanced_fences() {
    let mut g = LoopGuard::new();
    assert_eq!(
        g.record_call("fs_read_range", r#"{"path":"src/main.rs","start_line":1,"end_line":200}"#, None),
        GuardVerdict::Ok
    );
    assert!(matches!(
        g.record_call("fs_read_range", r#"{"path":"src/main.rs","start_line":40,"end_line":90}"#, None),
        GuardVerdict::Degraded(msg) if msg.contains("Subsumed retrieval")
    ));

    assert_eq!(
        g.record_call("pc_run_command_queued", r#"{"command":"cargo test -p orchestrator-runtime"}"#, None),
        GuardVerdict::Ok
    );
    assert!(matches!(
        g.record_call("pc_run_command_queued", r#"{"command":"cargo test -p orchestrator-runtime"}"#, None),
        GuardVerdict::Degraded(msg) if msg.contains("Test re-execution")
    ));

    let script_a = "import json, pathlib\ndef check_items(rows):\n    total = 0\n    for row in rows:\n        if row.get('active') and row.get('score', 0) > 10:\n            total += row['score']\n    return total\nprint(check_items([]))\n";
    let script_b = "import json, pathlib\ndef check_items(rows):\n    total = 0\n    for row in rows:\n        if row.get('active') and row.get('score', 0) > 12:\n            total += row['score']\n    return total\nprint(check_items([]))\n";
    assert_eq!(
        g.record_call("fs_patch", &serde_json::json!({"path":"tmp/test_a.py","content":script_a}).to_string(), None),
        GuardVerdict::Ok
    );
    assert!(matches!(
        g.record_call("fs_patch", &serde_json::json!({"path":"tmp/test_b.py","content":script_b}).to_string(), None),
        GuardVerdict::Degraded(msg) if msg.contains("Similar script generation")
    ));

    let mut mg = MidStreamGuard::new();
    let bad_block = format!(
        "```rust\n{}\n{}\n```\n",
        "fn broken() { if true { ".repeat(10),
        "let x = 1;\n".repeat(30)
    );
    assert!(mg.push_and_check(&bad_block));
    assert!(mg.last_reason().unwrap_or("").contains("Mid-Stream Static Rollback"));
}

#[test]
fn thinking_loop_breaker_and_consecutive_fail_guard_trip_deterministically() {
    let mut tg = ThinkingLoopGuard::new();
    for _ in 0..5 {
        assert!(tg.push_and_check("Wait, let me double check that... ").is_none());
    }
    tg.record_tool_call();
    for i in 0..6 {
        let tripped = tg.push_and_check("Wait, let me inspect again. ");
        if i < 5 {
            assert!(tripped.is_none());
        } else {
            assert!(tripped.unwrap().contains("Thinking Loop-Breaker"));
        }
    }

    let mut tg_len = ThinkingLoopGuard::new();
    let chunk_20k = "a".repeat(20_000);
    assert!(
        tg_len.push_and_check(&chunk_20k).is_none(),
        "20k chars must not trip the 48k ThinkingLoopGuard threshold"
    );
    assert!(
        tg_len.push_and_check(&chunk_20k).is_none(),
        "40k chars must not trip the 48k ThinkingLoopGuard threshold"
    );
    let tripped_48k = tg_len
        .push_and_check(&"a".repeat(8_000))
        .expect("48k chars without tools must trip ThinkingLoopGuard");
    assert!(tripped_48k.contains("Thinking Loop-Breaker"));

    let mut fg = ConsecutiveFailGuard::new();
    assert!(fg.record_failure("fs_patch", "Target not found at app.rs:42").is_none());
    assert!(fg.record_failure("fs_patch", "Target not found at app.rs:45").is_none());
    assert!(fg.record_failure("fs_patch", "Target not found at app.rs:48").is_none());
    let msg = fg
        .record_failure("fs_patch", "Target not found at app.rs:51")
        .unwrap();
    assert!(msg.contains("Fast-Escalate"));
    fg.record_success();
    assert!(fg.record_failure("fs_patch", "Target not found at app.rs:51").is_none());
}

#[test]
fn async_queue_and_polling_tools_never_false_positive_when_healthy() {
    // 1. Alternating submit -> status -> submit -> status (period 2) returns Ok.
    let mut g = LoopGuard::new();
    for _ in 0..4 {
        assert_eq!(
            g.record_call(
                "pc_run_command_queued",
                r#"{"action":"submit","command":"echo build step"}"#,
                None
            ),
            GuardVerdict::Ok
        );
        assert_eq!(
            g.record_call(
                "pc_run_command_queued",
                r#"{"action":"status","id":"job-1"}"#,
                None
            ),
            GuardVerdict::Ok
        );
    }

    // 2. Consecutive submits with distinct commands + list/wait polling return Ok.
    let mut g2 = LoopGuard::new();
    for cmd in [
        "cargo check -p orchestrator-core",
        "cargo test -p orchestrator-core",
        "cargo test -p orchestrator-runtime -- loop_guard",
        "cargo clippy -p orchestrator-runtime",
    ] {
        let args = serde_json::json!({"action": "submit", "command": cmd}).to_string();
        assert_eq!(g2.record_call("pc_run_command_queued", &args, None), GuardVerdict::Ok);
        assert_eq!(
            g2.record_call("pc_run_command_queued", r#"{"action":"list"}"#, None),
            GuardVerdict::Ok
        );
        assert_eq!(
            g2.record_call("pc_run_command_queued", r#"{"action":"wait","id":"job-9"}"#, None),
            GuardVerdict::Ok
        );
    }

    // 3. Alternating cockpit_resources + cockpit_tasks(delegate_status|get) returns Ok.
    let mut g3 = LoopGuard::new();
    for _ in 0..4 {
        assert_eq!(g3.record_call("cockpit_resources", "{}", None), GuardVerdict::Ok);
        assert_eq!(
            g3.record_call("cockpit_tasks", r#"{"action":"delegate_status","id":"bg-1"}"#, None),
            GuardVerdict::Ok
        );
        assert_eq!(
            g3.record_call("cockpit_tasks", r#"{"action":"get"}"#, None),
            GuardVerdict::Ok
        );
    }

    // 4. Repeated actual errors on pc_run_command_queued MUST still trip LoopGuard!
    let mut g4 = LoopGuard::new();
    let fail_args = r#"{"action":"submit","command":"cargo test --bad-flag"}"#;
    assert_eq!(
        g4.record_call("pc_run_command_queued", fail_args, Some("error: unexpected argument '--bad-flag'")),
        GuardVerdict::Ok
    );
    assert_eq!(
        g4.record_call("pc_run_command_queued", fail_args, Some("error: unexpected argument '--bad-flag'")),
        GuardVerdict::Ok
    );
    assert!(matches!(
        g4.record_call("pc_run_command_queued", fail_args, Some("error: unexpected argument '--bad-flag'")),
        GuardVerdict::Tripped(_)
    ));
}
