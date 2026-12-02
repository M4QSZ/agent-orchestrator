//! Pruebas unitarias de handoff, optimizador de prompts, topología, caché KV y esfuerzo dinámico.

use orchestrator_core::AgentKind;

use crate::accounts::AccountTelemetry;

use super::*;

#[test]
fn cold_large_context_is_worth_compacting_but_hot_cache_is_not() {
    assert!(break_even([(48_000, 0); 2], 0.1, 15_000).is_some());
    assert!(break_even([(1000, 47_000); 2], 0.1, 15_000).is_none());
    assert!(break_even([(6000, 0); 2], 1.0, 1000).is_none());
}

#[test]
fn structure_prompt_zero_cost_extracts_files_constraints_and_is_idempotent() {
    let raw = "Arregla el bug en crates/runtime/src/router.rs sin romper los tests existentes. Verifica con cargo test.";
    let structured = structure_prompt_zero_cost(raw);
    assert!(structured.starts_with("GOAL: "));
    assert!(structured.contains("FILES: crates/runtime/src/router.rs"));
    assert!(structured.contains("CONSTRAINTS: sin romper los tests existentes"));
    assert!(structured.contains("VERIFY: Verifica con cargo test"));
    // No duplication of constraint or verify inside GOAL
    let goal_line = structured.lines().next().unwrap_or("");
    assert!(!goal_line.contains("sin romper"));
    assert!(!goal_line.contains("cargo test"));
    assert_eq!(structure_prompt_zero_cost(&structured), structured);
}

#[test]
fn structure_prompt_zero_cost_strips_filler_splits_tasks_and_resolves_workspace_files() {
    let tmp = std::env::temp_dir().join(format!(
        "cockpit_structurer_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let nested = tmp.join("crates").join("ui").join("src");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("unique_panel.rs"), "// test").unwrap();

    let raw = "Hola, mira por favor arregla el color en unique_panel.rs, también limpia `keep_exact` y no toques sidebar.rs, gracias!";
    let out = structure_prompt_zero_cost_in_dir(raw, Some(&tmp));
    assert!(out.changed);
    assert_eq!(out.task_count, 2);
    assert_eq!(out.resolved_file_count, 1);
    assert!(out.structured.starts_with("GOAL: arregla el color en unique_panel.rs"));
    assert!(out.structured.contains("TASKS:\n- limpia `keep_exact`"));
    assert!(out.structured.contains("FILES: crates/ui/src/unique_panel.rs, sidebar.rs"));
    assert!(out.structured.contains("CONSTRAINTS: no toques sidebar.rs"));
    assert!(!out.structured.to_lowercase().contains("hola"));
    assert!(!out.structured.to_lowercase().contains("gracias"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn topology_breaker_and_cross_provider_verifier_behave_strictly() {
    assert_eq!(
        recommend_topology("Arregla el typo en router.rs"),
        OrchestrationTopology::SingleAgent
    );
    assert_eq!(
        recommend_topology("Ejecuta en paralelo la auditoría de UI y runtime"),
        OrchestrationTopology::CentralizedMultiAgent
    );
    record_engine_success(AgentKind::ClaudeCode);
    record_engine_success(AgentKind::CodexCli);
    record_engine_success(AgentKind::Antigravity);
    let verifier = pick_cross_provider_verifier(
        AgentKind::CodexCli,
        &[
            AgentKind::CodexCli,
            AgentKind::ClaudeCode,
            AgentKind::Antigravity,
        ],
    );
    assert_eq!(verifier, Some(AgentKind::ClaudeCode));
    let blind = build_blind_diff_review_prompt("Fix quota bug", "+let x = 1;", "1 passed");
    assert!(blind.contains("BLIND DIFF AUDIT"));
    assert!(blind.contains("Fix quota bug"));
    assert!(blind.contains("+let x = 1;"));
    assert!(blind.contains("1 passed"));

    record_engine_failure(AgentKind::ClaudeCode, "HTTP 429 rate limit", 120);
    assert!(is_engine_circuit_open(AgentKind::ClaudeCode));
    let failover = pick_failover_engine(
        AgentKind::CodexCli,
        &[
            AgentKind::CodexCli,
            AgentKind::ClaudeCode,
            AgentKind::Antigravity,
        ],
    );
    assert_eq!(failover, Some(AgentKind::Antigravity));
    record_engine_success(AgentKind::ClaudeCode);
}

#[test]
fn calibrated_classifier_fast_paths_without_decider_and_flags_ambiguous_scores() {
    assert!(!is_ambiguous_estimate(10));
    assert!(is_ambiguous_estimate(34));
    assert!(!is_ambiguous_estimate(48));
    assert!(is_ambiguous_estimate(66));
    assert!(!is_ambiguous_estimate(90));
    let (cls, provider) = classify_prompt_calibrated("hola, qué hora es?", false);
    assert_eq!(cls, TaskClass::Simple);
    assert!(provider.is_none());
}

#[test]
fn prompt_optimizer_instruction_and_cleaner_preserve_structure() {
    let es = build_prompt_optimizer_instruction(
        "Arregla app.rs",
        PromptOptimizeLanguage::KeepOriginal,
    );
    assert!(es.contains("Keep the SAME language"));
    assert!(es.contains("Arregla app.rs"));

    let en = build_prompt_optimizer_instruction("Arregla app.rs", PromptOptimizeLanguage::English);
    assert!(en.contains("technical English"));
    assert!(en.contains("do NOT translate quoted UI labels"));

    let fenced = "```text\nAquí tienes:\nGOAL: Fix app.rs\nFILES: crates/ui/src/app.rs\n```";
    assert_eq!(
        clean_ai_optimized_prompt(fenced),
        "GOAL: Fix app.rs\nFILES: crates/ui/src/app.rs"
    );
}

#[test]
fn kv_cache_stickiness_and_task_class_ema_adjust_scoring_safely() {
    let mut store = BenchmarkStore::default();
    for _ in 0..3 {
        record_turn_observation_for_task(
            &mut store,
            AgentKind::CodexCli,
            "gpt-6-luna",
            "GPT-6 Luna",
            2500,
            1200,
            true,
            None,
            Some(TaskClass::CodingMedium),
        );
    }
    let rec = store.entries.get("codex:gpt-6-luna").expect("recorded");
    let ts = rec.by_task.get("coding").expect("coding stats");
    assert_eq!(ts.measured_runs, 3);
    assert_eq!(ts.pass_runs, 3);
    assert!(ts.ema_pass_rate > 0.99);

    let cands = vec![
        CandidateModelInfo {
            kind: AgentKind::CodexCli,
            id: "gpt-6-luna".into(),
            label: "GPT-6 Luna".into(),
            efforts: vec![],
            is_free_hint: false,
            context_window: Some(256_000),
        },
        CandidateModelInfo {
            kind: AgentKind::ClaudeCode,
            id: "claude-sonnet-5-5".into(),
            label: "Claude Sonnet 5.5".into(),
            efforts: vec![],
            is_free_hint: false,
            context_window: Some(200_000),
        },
    ];
    let mut healthy = [
        EngineBudget {
            kind: AgentKind::ClaudeCode,
            logged_in: true,
            remaining_pct: Some(80.0),
            copilot_free_remaining_pct: None,
            opencode_connected_providers: vec![],
            reset_summary: None,
            exhausted_or_cooldown: false,
            windows_by_model: vec![],
        },
        EngineBudget {
            kind: AgentKind::CodexCli,
            logged_in: true,
            remaining_pct: Some(80.0),
            copilot_free_remaining_pct: None,
            opencode_connected_providers: vec![],
            reset_summary: None,
            exhausted_or_cooldown: false,
            windows_by_model: vec![],
        },
        EngineBudget {
            kind: AgentKind::Antigravity,
            logged_in: false,
            remaining_pct: None,
            copilot_free_remaining_pct: None,
            opencode_connected_providers: vec![],
            reset_summary: None,
            exhausted_or_cooldown: false,
            windows_by_model: vec![],
        },
        EngineBudget {
            kind: AgentKind::OpenCode,
            logged_in: false,
            remaining_pct: None,
            copilot_free_remaining_pct: None,
            opencode_connected_providers: vec![],
            reset_summary: None,
            exhausted_or_cooldown: false,
            windows_by_model: vec![],
        },
    ];
    let cold = recommend_model_with_stickiness(
        "Edita router.rs y corrige el bug de parsing",
        false,
        &cands,
        &healthy,
        &store,
        false,
        None,
    )
    .expect("cold pick");
    let warm = recommend_model_with_stickiness(
        "Edita router.rs y corrige el bug de parsing",
        false,
        &cands,
        &healthy,
        &store,
        false,
        Some(StickyCacheHint {
            kind: cold.kind,
            cached_tokens: 48_000,
        }),
    )
    .expect("warm pick");
    assert!(
        warm.score >= cold.score + 4.0,
        "expected sticky bonus: cold={} warm={}",
        cold.score,
        warm.score
    );
    assert!(warm.reason.contains("caché caliente"));

    healthy[0].remaining_pct = Some(10.0);
    healthy[1].remaining_pct = Some(10.0);
    let low_q = recommend_model_with_stickiness(
        "Edita router.rs y corrige el bug de parsing",
        false,
        &cands,
        &healthy,
        &store,
        false,
        Some(StickyCacheHint {
            kind: cold.kind,
            cached_tokens: 48_000,
        }),
    )
    .expect("low quota pick");
    assert!(!low_q.reason.contains("caché caliente"));
}

#[test]
fn agentic_abstention_and_dynamic_effort_behave_accurately() {
    assert!(matches!(
        evaluate_abstention("arreglalo por favor", false),
        AbstentionVerdict::Abstain { .. }
    ));
    assert_eq!(
        evaluate_abstention("Arregla el crash en app.rs", false),
        AbstentionVerdict::Proceed
    );
    assert_eq!(
        evaluate_abstention("arreglalo", true),
        AbstentionVerdict::Proceed
    );

    let low = recommend_dynamic_effort("haz push", false, 0);
    assert_eq!(low.effort, "low");
    assert_eq!(low.mode, EffortMode::ShortAnswer);

    let med = recommend_dynamic_effort("Agrega un test unitario para loop_guard.rs", false, 0);
    assert_eq!(med.effort, "medium");

    let high = recommend_dynamic_effort("Refactoriza arquitectura GPUI y deadlock", false, 0);
    assert_eq!(high.effort, "high");
    assert_eq!(high.mode, EffortMode::HeroCall);

    let retry = recommend_dynamic_effort("reintenta el fix", false, 2);
    assert_eq!(retry.effort, "high");

    assert!(is_failover_trigger(
        "Failed to authenticate: OAuth session expired"
    ));
    assert!(is_failover_trigger(
        "Your AI credits balance is too low to continue."
    ));
    assert!(is_failover_trigger("ECONNREFUSED: Unable to connect"));
    assert!(!is_failover_trigger("syntax error in main.rs"));

    let mut tel: [Option<AccountTelemetry>; 4] = [None, None, None, None];
    tel[0] = Some(AccountTelemetry {
        logged_in: true,
        note: Some("OAuth session expired".into()),
        ..Default::default()
    });
    tel[1] = Some(AccountTelemetry {
        logged_in: true,
        ..Default::default()
    });
    tel[2] = Some(AccountTelemetry {
        logged_in: true,
        ..Default::default()
    });
    let picked = pick_failover_candidate(
        AgentKind::Antigravity,
        "Arregla bug en router.rs",
        &tel,
        &BenchmarkStore::default(),
        &[],
    )
    .expect("should pick healthy non-AGY non-expired-Claude fallback");
    assert_ne!(picked.0, AgentKind::Antigravity);
    assert_ne!(picked.0, AgentKind::ClaudeCode);
}
