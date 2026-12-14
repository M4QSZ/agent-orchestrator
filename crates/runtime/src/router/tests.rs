//! Pruebas unitarias de clasificación, ranking de modelos, pacing de cuota, cascada y failover.

use chrono::Utc;
use orchestrator_core::AgentKind;

use crate::accounts::{AccountTelemetry, PlanQuotaWindow};

use super::budget::recommend_for_class;
use super::subagents::baseline_subagent_candidates;
use super::*;

#[test]
fn cascade_accepts_clean_draft_and_escalates_on_failure_or_blocker() {
    assert_eq!(
        should_escalate_cascade(
            true,
            "Parche aplicado y pruebas ok",
            &["src/lib.rs".into()],
            false,
            None
        ),
        None
    );
    assert!(should_escalate_cascade(true, "OK", &[], false, None).is_some());
    assert!(
        should_escalate_cascade(true, "OK", &["a.rs".into()], false, Some("exit 1")).is_some()
    );
    assert!(
        should_escalate_cascade(
            true,
            "No pude resolver el lifetime",
            &["a.rs".into()],
            false,
            None
        )
        .is_some()
    );
    assert_eq!(
        should_escalate_cascade(true, "Resumen listo", &[], true, None),
        None
    );
}

#[test]
fn ranks_free_routes_by_local_evidence_and_keeps_unavailable_rows() {
    let mut candidates = baseline_subagent_candidates();
    candidates.push(CandidateModelInfo {
        kind: AgentKind::OpenCode,
        id: "google/gemini-4-carbon".into(),
        label: "API con precio desconocido".into(),
        efforts: vec![],
        is_free_hint: true,
        context_window: None,
    });
    let deepseek = "opencode/deepseek-v4.1-flash-free";
    let big_pickle = "opencode/big-pickle";
    let mut benchmarks = BenchmarkStore::default();
    for (model, samples) in [
        (deepseek, [true, true, false].as_slice()),
        (big_pickle, [false].as_slice()),
    ] {
        for &passed in samples {
            record_turn_observation(
                &mut benchmarks,
                AgentKind::OpenCode,
                model,
                model,
                30_000,
                1_000,
                passed,
                (!passed).then(|| "error de ejecución".into()),
            );
        }
    }
    let telemetry = [
        None,
        None,
        None,
        Some(AccountTelemetry {
            providers: vec!["openrouter".into(), "google".into()],
            ..Default::default()
        }),
    ];
    let budgets = compute_engine_budgets(&telemetry, [None; 4]);
    let comparison = rank_model_values(TaskClass::Simple, &candidates, &budgets, &benchmarks);
    let row = |id: &str| comparison.iter().find(|row| row.model_id == id).unwrap();
    assert!(row(deepseek).score.unwrap() > row(big_pickle).score.unwrap());
    assert_eq!(row("google/gemini-4-carbon").tier, ValueTier::Unranked);
    assert_eq!(
        row("google/gemini-4-carbon").cost_tier,
        CostTier::UnverifiedApi
    );
    assert_eq!(
        classify_cost_tier(AgentKind::OpenCode, "google/gemini-4-hydrogen", true),
        CostTier::Free
    );
    let auto =
        recommend_for_class(TaskClass::Simple, &candidates, &budgets, &benchmarks, false, None)
            .unwrap();
    assert_eq!(comparison[0].model_id, auto.model_id);
    assert_eq!(auto.remaining_pct, None);
}

#[test]
fn classifies_task_tiers_with_zero_api_tokens() {
    assert_eq!(
        classify_prompt("hola, qué hora es?", false),
        TaskClass::Simple
    );
    assert_eq!(
        classify_prompt("arregla el error en cargo check", false),
        TaskClass::CodingMedium
    );
    assert_eq!(
        classify_prompt(
            "diseña la arquitectura completa y arregla el deadlock",
            false
        ),
        TaskClass::DeepArchitecture
    );
    assert_eq!(
        classify_prompt("revisa esto", true),
        TaskClass::VisionOrMegaContext
    );
}

#[test]
fn estimates_work_from_signals_not_substrings_or_text_length() {
    let plain = estimate_prompt("hola, aquí estoy", false);
    let window = estimate_prompt("cambia el botón en la pantalla principal", false);
    let architecture =
        estimate_prompt("rediseña la arquitectura y verifica la concurrencia", false);
    let summary = estimate_prompt(&format!("resume este texto: {}", "notas ".repeat(800)), false);
    assert_eq!(plain.class, TaskClass::Simple);
    assert_eq!(summary.class, TaskClass::Simple);
    assert_eq!(window.class, TaskClass::CodingMedium);
    assert_eq!(architecture.class, TaskClass::DeepArchitecture);
    assert!(plain.score < window.score && window.score < architecture.score);
}

#[test]
fn saves_paid_tokens_on_simple_tasks_and_shifts_away_from_low_quota_engines() {
    let store = BenchmarkStore::default();
    let cands = vec![
        CandidateModelInfo {
            kind: AgentKind::OpenCode,
            id: "github-copilot/gpt-5-mini".into(),
            label: "GPT-5 Mini".into(),
            efforts: vec!["medium".into()],
            is_free_hint: true,
            context_window: Some(200_000),
        },
        CandidateModelInfo {
            kind: AgentKind::ClaudeCode,
            id: "claude-opus-5-5".into(),
            label: "Opus 5.5".into(),
            efforts: vec!["high".into()],
            is_free_hint: false,
            context_window: Some(1_000_000),
        },
        CandidateModelInfo {
            kind: AgentKind::CodexCli,
            id: "gpt-6.1-terra".into(),
            label: "GPT-6.1 Terra".into(),
            efforts: vec!["high".into()],
            is_free_hint: false,
            context_window: Some(500_000),
        },
    ];

    let healthy = [
        Some(AccountTelemetry {
            logged_in: true,
            windows: vec![PlanQuotaWindow {
                label: "7d".into(),
                used_percent: 10.0,
                reset_label: None,
                reset_at_epoch: None,
                window_minutes: None,
            }],
            ..Default::default()
        }),
        Some(AccountTelemetry {
            logged_in: true,
            windows: vec![PlanQuotaWindow {
                label: "7d".into(),
                used_percent: 12.0,
                reset_label: None,
                reset_at_epoch: None,
                window_minutes: None,
            }],
            ..Default::default()
        }),
        None,
        Some(AccountTelemetry {
            logged_in: true,
            providers: vec!["github-copilot".into()],
            ..Default::default()
        }),
    ];
    let b_healthy = compute_engine_budgets(&healthy, [None; 4]);
    let simple_pick =
        recommend_model("hola resumelo corto", false, &cands, &b_healthy, &store, false).unwrap();
    assert_eq!(simple_pick.cost_tier, CostTier::Free);

    let claude_low = [
        Some(AccountTelemetry {
            logged_in: true,
            windows: vec![PlanQuotaWindow {
                label: "7d".into(),
                used_percent: 95.0,
                reset_label: None,
                reset_at_epoch: None,
                window_minutes: None,
            }],
            ..Default::default()
        }),
        healthy[1].clone(),
        None,
        healthy[3].clone(),
    ];
    let b_low = compute_engine_budgets(&claude_low, [None; 4]);
    let deep_pick = recommend_model(
        "refactoriza la arquitectura y elimina el deadlock",
        false,
        &cands,
        &b_low,
        &store,
        false,
    )
    .unwrap();
    assert_eq!(deep_pick.kind, AgentKind::CodexCli);
    assert_eq!(deep_pick.model_id, "gpt-6.1-terra");
}

#[test]
fn picks_free_or_available_budget_subagent_and_never_uses_inactive_go() {
    let store = BenchmarkStore::default();
    let mut tel = [None, None, None, None];
    tel[0] = Some(AccountTelemetry {
        logged_in: true,
        windows: vec![PlanQuotaWindow {
            label: "7d".into(),
            used_percent: 92.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: None,
        }],
        ..Default::default()
    });
    tel[1] = Some(AccountTelemetry {
        logged_in: true,
        windows: vec![PlanQuotaWindow {
            label: "7d".into(),
            used_percent: 15.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: None,
        }],
        ..Default::default()
    });
    tel[3] = Some(AccountTelemetry {
        logged_in: true,
        ..Default::default()
    });
    let (k, m, _why) = pick_auto_subagent("resume esto en 2 palabras", &tel, &store, &[]).unwrap();
    assert!(!m.starts_with("opencode-go/"));
    assert_ne!(k, AgentKind::ClaudeCode);
}

#[test]
fn burn_rate_pacing_rewards_imminent_reset_and_penalizes_fast_burn() {
    let now = 1_800_000_000i64;
    let fast_burn = PlanQuotaWindow {
        label: "Ventana 5h".into(),
        used_percent: 75.0,
        reset_label: None,
        reset_at_epoch: Some(now + 4 * 3600),
        window_minutes: Some(300),
    };
    let imminent_reset = PlanQuotaWindow {
        label: "Ventana 5h".into(),
        used_percent: 75.0,
        reset_label: None,
        reset_at_epoch: Some(now + 10 * 60),
        window_minutes: Some(300),
    };
    let w_fast = quota_pacing_weight(Some(25.0), Some(&fast_burn), now);
    let w_soon = quota_pacing_weight(Some(25.0), Some(&imminent_reset), now);
    let w_plain = quota_pacing_weight(Some(25.0), None, now);
    assert!(w_fast < w_plain);
    assert!(w_soon > 5.0);
    assert!(w_soon - w_fast > 30.0);
}

#[test]
fn separates_info_only_from_code_and_prefers_neon_for_review_and_hydrogen_for_creation() {
    assert_eq!(
        classify_model_role(AgentKind::Antigravity, "gemini-3.8-flash-medium"),
        ModelRole::InfoOnly
    );
    assert_eq!(
        classify_model_role(AgentKind::Antigravity, "gemini-4-neon-medium"),
        ModelRole::CodeCapable
    );
    assert_eq!(
        classify_model_role(AgentKind::Antigravity, "gemini-4-hydrogen-medium"),
        ModelRole::CodeCapable
    );

    let store = BenchmarkStore::default();
    let agy_ok = AccountTelemetry {
        logged_in: true,
        ..Default::default()
    };
    let codex_ok = AccountTelemetry {
        logged_in: true,
        ..Default::default()
    };
    let tel: [Option<AccountTelemetry>; 4] = [None, Some(codex_ok.clone()), Some(agy_ok), None];

    let (_, rev_model, rev_why) = pick_auto_subagent_for(
        "Audita crates/runtime/src/router.rs y pule errores",
        true,
        &tel,
        &store,
        &[],
    )
    .unwrap();
    assert_eq!(rev_model, "gemini-4-neon-medium");
    assert!(rev_why.contains("Revisión/Pulido"));
    assert!(rev_why.contains("Neon"));

    let (_, cre_model, cre_why) = pick_auto_subagent_for(
        "Crea un nuevo módulo crates/runtime/src/cache.rs desde cero",
        false,
        &tel,
        &store,
        &[],
    )
    .unwrap();
    assert_eq!(cre_model, "gpt-6.2-sol");
    assert!(cre_why.contains("Creación"));
    assert!(cre_why.contains("GPT-6.2 Sol"));

    let tel_no_agy: [Option<AccountTelemetry>; 4] = [None, Some(codex_ok), None, None];
    let (_, fb_model, fb_why) = pick_auto_subagent_for(
        "Revisa y mejora crates/ui/src/app.rs",
        true,
        &tel_no_agy,
        &store,
        &[],
    )
    .unwrap();
    assert_ne!(
        classify_model_role(AgentKind::CodexCli, &fb_model),
        ModelRole::InfoOnly
    );
    assert!(fb_why.contains("fallback tras"));
    assert!(fb_why.contains("Neon"));
}

#[test]
fn failover_skips_exhausted_codex_5h_and_cooldown_engines() {
    let now = Utc::now().timestamp();
    let codex_exhausted = AccountTelemetry {
        logged_in: true,
        windows: vec![
            PlanQuotaWindow {
                label: "5h".into(),
                used_percent: 100.0,
                reset_label: Some("en 2h".into()),
                reset_at_epoch: Some(now + 7200),
                window_minutes: Some(300),
            },
            PlanQuotaWindow {
                label: "7d".into(),
                used_percent: 30.0,
                reset_label: None,
                reset_at_epoch: None,
                window_minutes: Some(10_080),
            },
        ],
        ..Default::default()
    };
    let agy_ok = AccountTelemetry {
        logged_in: true,
        windows: vec![PlanQuotaWindow {
            label: "Gemini Flash".into(),
            used_percent: 10.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: None,
        }],
        ..Default::default()
    };
    let claude_ok = AccountTelemetry {
        logged_in: true,
        windows: vec![PlanQuotaWindow {
            label: "5h".into(),
            used_percent: 20.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: Some(300),
        }],
        ..Default::default()
    };
    let tel = [Some(claude_ok), Some(codex_exhausted), Some(agy_ok), None];
    let store = BenchmarkStore::default();
    let picked = pick_failover_candidate_with_cooldowns(
        AgentKind::OpenCode,
        "hola",
        &tel,
        [Some(now + 300), None, None, None],
        &store,
        &[],
    )
    .expect("should find healthy AGY fallback");
    assert_eq!(picked.0, AgentKind::Antigravity);
}

#[test]
fn paid_credits_wall_fails_over_to_code_capable_paid_engine() {
    let healthy = |label: &str| AccountTelemetry {
        logged_in: true,
        windows: vec![PlanQuotaWindow {
            label: label.into(),
            used_percent: 10.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: None,
        }],
        ..Default::default()
    };
    let tel = [
        Some(healthy("5h")),
        Some(healthy("5h")),
        Some(healthy("Gemini")),
        None,
    ];
    let picked = pick_failover_candidate_for_error(
        AgentKind::Antigravity,
        "Your AI credits balance is too low to continue.",
        "hola",
        &tel,
        [None, None, None, None],
        &BenchmarkStore::default(),
        &[],
    )
    .expect("paid fallback should be available");
    assert_ne!(picked.0, AgentKind::OpenCode);
    assert!(matches!(
        picked.0,
        AgentKind::ClaudeCode | AgentKind::CodexCli
    ));
    assert_eq!(
        classify_model_role(picked.0, &picked.1),
        ModelRole::CodeCapable,
        "paid failover should not downgrade to InfoOnly model like Haiku/Flash: got {}",
        picked.1
    );
    assert!(picked.3.contains("motor de pago"));
}

#[test]
fn paid_engine_never_degrades_to_free_when_no_paid_engine_is_healthy() {
    let tel = [None, None, None, None];
    for failed in [
        AgentKind::ClaudeCode,
        AgentKind::CodexCli,
        AgentKind::Antigravity,
    ] {
        for err in [
            "HTTP 429: insufficient_quota",
            "Your AI credits balance is too low to continue.",
            "503 overloaded",
            "long_run_retry",
            "",
        ] {
            let picked = pick_failover_candidate_for_error(
                failed,
                err,
                "hola",
                &tel,
                [None, None, None, None],
                &BenchmarkStore::default(),
                &[],
            );
            assert!(
                picked.is_none(),
                "paid engine {failed:?} must never degrade to free OpenCode on {err:?}, got {picked:?}"
            );
        }
        assert_eq!(pick_failover_engine(failed, &[AgentKind::OpenCode]), None);
    }
}

#[test]
fn paid_non_quota_failover_also_stays_on_paid_engines() {
    let healthy = |label: &str| AccountTelemetry {
        logged_in: true,
        windows: vec![PlanQuotaWindow {
            label: label.into(),
            used_percent: 15.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: None,
        }],
        ..Default::default()
    };
    let tel = [
        Some(healthy("5h")),
        Some(healthy("5h")),
        Some(healthy("Gemini")),
        Some(AccountTelemetry {
            logged_in: true,
            ..Default::default()
        }),
    ];
    let picked = pick_failover_candidate_for_error(
        AgentKind::Antigravity,
        "503 overloaded",
        "sigue",
        &tel,
        [None, None, None, None],
        &BenchmarkStore::default(),
        &[],
    )
    .expect("should pick healthy paid engine");
    assert!(matches!(
        picked.0,
        AgentKind::ClaudeCode | AgentKind::CodexCli
    ));
    assert_eq!(classify_model_role(picked.0, &picked.1), ModelRole::CodeCapable);
}

#[test]
fn authoritative_discovery_prunes_retired_models_from_subagent_and_failover() {
    let live_agy = vec![
        crate::models::DiscoveredModel {
            id: "gemini-4-carbon".into(),
            label: "Gemini 4 Carbon".into(),
            kind: AgentKind::Antigravity,
            hint: "Live".into(),
            efforts: vec!["low".into(), "medium".into(), "high".into()],
            context_window: Some(1_000_000),
            is_free: false,
            source: "agy-cli".into(),
        },
        crate::models::DiscoveredModel {
            id: "gemini-4-neon".into(),
            label: "Gemini 4 Neon".into(),
            kind: AgentKind::Antigravity,
            hint: "Live".into(),
            efforts: vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()],
            context_window: Some(1_000_000),
            is_free: false,
            source: "agy-cli".into(),
        },
    ];
    let cands = super::subagents::merge_discovered_candidates(&live_agy);
    assert!(!cands.iter().any(|c| c.kind == AgentKind::Antigravity && c.id.contains("3.8-flash")));
    assert!(!cands.iter().any(|c| c.kind == AgentKind::Antigravity && c.id.contains("4-argon")));
    assert!(cands.iter().any(|c| c.kind == AgentKind::Antigravity && c.id == "gemini-4-carbon-medium"));

    let agy_ok = AccountTelemetry {
        logged_in: true,
        windows: vec![PlanQuotaWindow {
            label: "Gemini Models · 5h".into(),
            used_percent: 10.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: Some(300),
        }],
        ..Default::default()
    };
    let tel = [None, None, Some(agy_ok), None];
    let picked = pick_failover_candidate_for_error(
        AgentKind::CodexCli,
        "HTTP 429 rate limit",
        "arregla el bug en router.rs",
        &tel,
        [None, None, None, None],
        &BenchmarkStore::default(),
        &live_agy,
    )
    .expect("should fail over to live AGY model");
    assert_eq!(picked.0, AgentKind::Antigravity);
    assert!(
        picked.1 == "gemini-4-carbon-medium" || picked.1 == "gemini-4-neon-medium",
        "expected live suffixed AGY model, got {}",
        picked.1
    );
}

#[test]
fn detects_multi_task_prompts_and_routes_domains_and_efforts_smartly() {
    // 1. Multi-task detection (bullet lists, numbered lists, conjunctions, multi-module scopes).
    assert_eq!(detect_multi_task_signals("Fix the typo in README.md"), (false, 1));
    assert_eq!(
        recommend_topology("Fix the typo in README.md"),
        OrchestrationTopology::SingleAgent
    );

    let bullet_prompt = "Do the following:\n- Fix the sidebar button styling in crates/ui\n- Add unit tests for LoopGuard in crates/runtime\n- Update tasks_store evidence tracking";
    assert_eq!(detect_multi_task_signals(bullet_prompt), (true, 3));

    let five_bullet_prompt = "Do all 5:\n- Update theme tokens in crates/ui\n- Fix LoopGuard in crates/runtime\n- Add Colab CLI diagnostics\n- Redesign To-Do modal layout\n- Sync Cluster settings cards";
    assert_eq!(detect_multi_task_signals(five_bullet_prompt), (true, 5));

    let seven_bullet_prompt = "Do all 7:\n- Task one with full detail\n- Task two with full detail\n- Task three with full detail\n- Task four with full detail\n- Task five with full detail\n- Task six with full detail\n- Task seven with full detail";
    assert_eq!(detect_multi_task_signals(seven_bullet_prompt), (true, 5));
    assert_eq!(
        recommend_topology(bullet_prompt),
        OrchestrationTopology::CentralizedMultiAgent
    );

    let conj_prompt = "Fix the login bug in crates/runtime/src/auth.rs and also update the modal component in crates/ui/src/modal.rs";
    assert!(detect_multi_task_signals(conj_prompt).0);
    assert_eq!(
        recommend_topology(conj_prompt),
        OrchestrationTopology::CentralizedMultiAgent
    );

    // 2. Domain classification & dynamic effort recommendation.
    assert_eq!(
        detect_delegate_domain("Create a new sidebar modal component with GPUI layout in crates/ui"),
        "ui_frontend"
    );
    assert_eq!(
        detect_delegate_domain("Fix concurrency deadlock in crates/runtime architecture"),
        "backend_arch"
    );
    assert_eq!(
        detect_delegate_domain("Write unit tests and regression test coverage with cargo test"),
        "tests_qa"
    );
    assert_eq!(
        detect_delegate_domain("Summarize the README documentation"),
        "docs_quick"
    );
    assert_eq!(
        recommend_delegate_effort(
            "Summarize the README documentation",
            true,
            DelegateIntent::InfoSearch,
            TaskClass::Simple
        ),
        "low"
    );
    assert_eq!(
        recommend_delegate_effort(
            "Fix concurrency deadlock in crates/runtime",
            false,
            DelegateIntent::CodeCreate,
            TaskClass::DeepArchitecture
        ),
        "high"
    );

    // 3. Domain-aware subagent selection: UI -> Sonnet 5.5, backend arch -> Opus 5.5, quick docs -> fast/free.
    let healthy = AccountTelemetry {
        logged_in: true,
        windows: vec![PlanQuotaWindow {
            label: "7d".into(),
            used_percent: 10.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: None,
        }],
        ..Default::default()
    };
    let all_healthy = [
        Some(healthy.clone()),
        Some(healthy.clone()),
        Some(healthy.clone()),
        Some(AccountTelemetry {
            logged_in: true,
            ..Default::default()
        }),
    ];
    let store = BenchmarkStore::default();

    let (ui_kind, ui_model, _) = pick_auto_subagent_for(
        "Crea un nuevo componente sidebar con GPUI layout en crates/ui/src/sidebar.rs",
        false,
        &all_healthy,
        &store,
        &[],
    )
    .unwrap();
    assert_eq!(ui_kind, AgentKind::ClaudeCode);
    assert!(ui_model.contains("sonnet"), "ui_model={ui_model}");

    let (arch_kind, arch_model, _) = pick_auto_subagent_for(
        "Implementa un nuevo scheduler sin deadlock ni race condition en crates/runtime",
        false,
        &all_healthy,
        &store,
        &[],
    )
    .unwrap();
    assert_eq!(arch_kind, AgentKind::ClaudeCode);
    assert!(arch_model.contains("opus"), "arch_model={arch_model}");

    let (quick_kind, quick_model, _) = pick_auto_subagent_for(
        "Resume brevemente qué hace este repo",
        true,
        &all_healthy,
        &store,
        &[],
    )
    .unwrap();
    assert_eq!(quick_kind, AgentKind::OpenCode);
    assert!(!quick_model.contains("opus"), "quick_model={quick_model}");

    // 4. Auto Mode routing: quick single-file typo stays CodingMedium (not DeepArchitecture),
    // while multi-task 3-workstream edits escalate to DeepArchitecture.
    let quick_fix = estimate_prompt("Fix typo in crates/runtime/src/router/mod.rs", false);
    assert_eq!(quick_fix.class, TaskClass::CodingMedium);
    let multi_edit = estimate_prompt(bullet_prompt, false);
    assert_eq!(multi_edit.class, TaskClass::DeepArchitecture);
}
