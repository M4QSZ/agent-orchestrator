//! Pruebas unitarias de compactación, rebase, enmascaramiento y handoffs.

use super::text::filter_structural_diff_output;
use super::*;

fn user(text: &str) -> HistoryTurn<'_> {
    HistoryTurn {
        user: true,
        text,
        error: None,
        edited_file: None,
    }
}

#[test]
fn warm_sessions_send_only_unsynced_turns() {
    let history = [
        user("Objetivo privado anterior"),
        user("Último ajuste en Cargo.toml"),
    ];
    assert!(build(&history, 2, "sigue").combine("sigue".into()) == "sigue");
    let gap = build(&history, 1, "sigue");
    assert!(!gap.text.contains("Objetivo privado anterior"));
    assert!(gap.text.contains("Último ajuste en Cargo.toml"));
}

#[test]
fn compaction_keeps_constraints_evidence_and_full_new_request() {
    let verbose = format!("Inicio{}Final", "á漢🌐".repeat(2_000));
    let history = [
        user("Objetivo inicial: conectar PC y teléfono"),
        user("Nunca renombres el protocolo Mesh"),
        user("Guarda los diagnósticos"),
        user("Mantén la cola remota"),
        HistoryTurn {
            user: false,
            text: &verbose,
            error: Some("error 403"),
            edited_file: Some("src/remote.rs"),
        },
    ];
    let capsule = build(&history, 0, "Revisa Mesh");
    assert!(capsule.text.len() <= CAPSULE_BYTES);
    assert!(capsule.original_bytes > CAPSULE_BYTES * 2);
    for evidence in [
        "PC y teléfono",
        "Nunca renombres",
        "cola remota",
        "error 403",
        "src/remote.rs",
        "Inicio",
        "Final",
    ] {
        assert!(capsule.text.contains(evidence), "Falta {evidence}");
    }
    assert!(capsule.combine(verbose.clone()).ends_with(&verbose));
}

#[test]
fn hot_cache_is_preserved_except_near_the_context_limit() {
    assert_eq!(rebase_reason([(1_000, 45_000); 2], Some(100_000)), None);
    assert_eq!(
        rebase_reason([(1_100, 60_000); 2], Some(100_000)),
        Some(RebaseReason::NearWindow)
    );
    assert_eq!(
        rebase_reason([(1_100, 88_000); 2], Some(100_000)),
        Some(RebaseReason::NearWindow)
    );
    assert_eq!(rebase_reason([(1_100, 90_000); 2], Some(1_000_000)), None);
    assert_eq!(rebase_reason([(12_000, 95_000); 2], Some(1_000_000)), None);
    assert_eq!(
        rebase_reason([(2_000, 120_000); 2], Some(1_000_000)),
        Some(RebaseReason::NearWindow)
    );
    assert_eq!(
        rebase_reason([(48_000, 0); 2], None),
        Some(RebaseReason::ColdContext)
    );
    assert_eq!(rebase_reason([(48_000, 0), (3_000, 0)], None), None);
}

#[test]
fn html_error_dumps_are_stripped_from_capsule() {
    let html_err =
        "HTTP 403: <html><head><style>body{color:red}</style></head><body>Ray ID: abc</body></html>";
    let history = [HistoryTurn {
        user: false,
        text: "Falló",
        error: Some(html_err),
        edited_file: None,
    }];
    let capsule = build(&history, 0, "revisa");
    assert!(capsule.text.contains("HTTP 403:"));
    assert!(capsule.text.contains("[HTML omitted]"));
    assert!(!capsule.text.contains("<style>"));
}

#[test]
fn static_prefix_is_byte_identical_across_turns_and_masking_protects_active_files() {
    let prefix = "# Reglas fijas\n# Repomap\n- crates/runtime/src/lib.rs: router";
    let h1 = [user("turno 1")];
    let h2 = [user("turno 1"), user("turno 2"), user("turno 3")];
    let l1 = build_layout(prefix, &h1, 0, "paso 1");
    let l2 = build_layout(prefix, &h2, 0, "paso 2");
    assert_eq!(l1.static_prefix.as_bytes(), l2.static_prefix.as_bytes());

    let big = "x".repeat(600);
    let obs = [
        ToolObservation {
            tool: "fs_read_range",
            target: "old.rs",
            output: &big,
            is_error: false,
            is_diff: false,
            age: 4,
        },
        ToolObservation {
            tool: "fs_read_range",
            target: "active.rs",
            output: &big,
            is_error: false,
            is_diff: false,
            age: 4,
        },
        ToolObservation {
            tool: "cargo_test",
            target: "test",
            output: &big,
            is_error: true,
            is_diff: false,
            age: 5,
        },
    ];
    let masked = mask_observations(&obs, &["active.rs"]);
    assert!(masked[0].contains("Observación omitida"));
    assert!(!masked[1].contains("Observación omitida"));
    assert!(!masked[2].contains("Observación omitida"));

    let handoff =
        build_handoff_5_lines("Ahorrar tokens", "Fase 1 lista", &["app.rs"], None, "Fase 2");
    assert_eq!(handoff.lines().count(), 5);
    assert!(handoff.starts_with("GOAL: "));
}

#[test]
fn handoff_draft_allows_disabling_sections_and_reduces_tokens() {
    let history = [
        user("Objetivo inicial: optimizar memoria"),
        HistoryTurn {
            user: false,
            text: "Se analizó el allocator y el caché",
            error: Some("OOM en test_big"),
            edited_file: Some("src/mem.rs"),
        },
    ];
    let full = build_handoff_draft(&history, 0, "seguir", &std::collections::HashSet::new());
    assert!(full.sections.len() >= 3);
    let mut disabled = std::collections::HashSet::new();
    disabled.insert("last_reply".to_string());
    let trimmed = build_handoff_draft(&history, 0, "seguir", &disabled);
    assert!(trimmed.total_tokens() < full.total_tokens());
    let rendered = trimmed.render_enabled();
    assert!(!rendered.text.contains("Se analizó el allocator"));
    assert!(rendered.text.contains("OOM en test_big"));
}

#[test]
fn filter_structural_diff_keeps_hunks_and_caps_bytes() {
    let raw = "diff --git a/crates/ui/src/app.rs b/crates/ui/src/app.rs\n\
--- a/crates/ui/src/app.rs\n\
+++ b/crates/ui/src/app.rs\n\
@@ -120,0 +121,4 @@ fn render_bar()\n\
+    let a = 1;\n\
+    let b = 2;\n\
+    let c = 3;\n\
+    let d = 4;\n";
    let micro = filter_structural_diff_output(raw, 600);
    assert!(micro.contains("* crates/ui/src/app.rs"));
    assert!(micro.contains("@@ -120,0 +121,4 @@ fn render_bar()"));
    assert!(micro.contains("+let a = 1;"));
    assert!(
        !micro.contains("+let d = 4;"),
        "should cap at 3 changed lines per hunk"
    );
}

#[test]
fn query_conditioned_capsule_surfaces_old_matching_assistant_decision() {
    let filler = "x".repeat(800);
    let history = [
        user("Configura el proyecto inicial"),
        HistoryTurn {
            user: false,
            text: "Se decidió usar SQLite WAL en vpn_badge.rs para evitar bloqueos",
            error: Some("SQLITE_BUSY en vpn_badge.rs"),
            edited_file: Some("crates/ui/src/vpn_badge.rs"),
        },
        user(&filler),
        HistoryTurn {
            user: false,
            text: &filler,
            error: None,
            edited_file: None,
        },
        user("Cambia color de botones"),
        HistoryTurn {
            user: false,
            text: "Colores actualizados en theme.rs",
            error: None,
            edited_file: Some("theme.rs"),
        },
        user("Revisa footer"),
        HistoryTurn {
            user: false,
            text: "Footer alineado",
            error: None,
            edited_file: None,
        },
    ];
    let cap = build(&history, 0, "Volvió a salir SQLITE_BUSY en vpn_badge.rs");
    assert!(
        cap.text.contains("Contexto histórico relevante a esta consulta")
            && cap.text.contains("SQLite WAL en vpn_badge.rs"),
        "capsule={}",
        cap.text
    );
}

#[test]
fn rebase_handoff_relativizes_paths_drops_stale_errors_and_avoids_duplicate_next() {
    let cwd = std::path::Path::new(r"C:\Users\Developer\repo");
    let history = [
        user("Objetivo inicial: rediseñar menús\n\n[Adjuntos: captura-123.png (40 KB)]"),
        HistoryTurn {
            user: false,
            text: "Falló temporalmente",
            error: Some("This model is currently experiencing high demand. Please try again later."),
            edited_file: None,
        },
        user("Nunca borres los atajos Ctrl+N"),
        user("Ahora revisemos la compactación"),
        HistoryTurn {
            user: false,
            text: "Commit 6220f7f subido a origin/main con éxito",
            error: None,
            edited_file: Some(r"C:\Users\Developer\repo\crates\ui\src\app.rs"),
        },
    ];
    let cap = build_rebase_handoff(
        &history,
        &[r"C:\Users\Developer\repo\crates\ui\src\app.rs"],
        "aplica los cambios",
        Some(cwd),
    );
    assert!(
        cap.text.contains("FILES: crates/ui/src/app.rs"),
        "cap={}",
        cap.text
    );
    assert!(
        !cap.text.contains("captura-123.png"),
        "attachments noise should be stripped"
    );
    assert!(
        !cap.text.contains("high demand"),
        "stale/transient error should be dropped"
    );
    assert!(
        !cap.text.contains("NEXT:"),
        "should not duplicate current request in NEXT:"
    );
    assert!(cap.text.contains("Nunca borres"), "constraints must survive");
    assert!(cap.text.contains("compactación"), "recent topic must survive");
    assert!(
        cap.combine("aplica los cambios".into())
            .ends_with("aplica los cambios")
    );
}

#[test]
fn compaction_profile_resolves_families_thresholds_and_min_floor() {
    use orchestrator_core::AgentKind;

    let claude = CompactionProfile::for_model(AgentKind::ClaudeCode, "claude-opus-5-5", "Opus 5.5");
    assert_eq!(claude.family, ModelFamily::Claude);
    assert_eq!(claude.near_window_threshold(Some(200_000)), 56_000);
    assert!((claude.cache_read_ratio - 0.10).abs() < f64::EPSILON);

    let claude_via_agy = CompactionProfile::for_model(
        AgentKind::Antigravity,
        "claude-sonnet-5-5",
        "Claude Sonnet 5.5",
    );
    assert_eq!(claude_via_agy.family, ModelFamily::Claude);

    let codex = CompactionProfile::for_model(AgentKind::CodexCli, "gpt-6.2-sol", "GPT-6.2 Sol");
    assert_eq!(codex.family, ModelFamily::GptCodex);
    assert_eq!(codex.near_window_threshold(Some(256_000)), 72_000);

    let gemini =
        CompactionProfile::for_model(AgentKind::Antigravity, "gemini-4-neon", "Gemini 4 Neon");
    assert_eq!(gemini.family, ModelFamily::Gemini);
    assert_eq!(gemini.near_window_threshold(Some(1_000_000)), 112_000);
    assert!((gemini.cache_read_ratio - 0.05).abs() < f64::EPSILON);

    let deepseek = CompactionProfile::for_model(
        AgentKind::OpenCode,
        "opencode/deepseek-v4.1-flash-free",
        "DeepSeek V4.1 Flash",
    );
    assert_eq!(deepseek.family, ModelFamily::FrontierOpenWeight);
    assert_eq!(deepseek.near_window_threshold(Some(128_000)), 40_000);
    assert!(deepseek.rich_handoff);

    let qwen = CompactionProfile::for_model(
        AgentKind::OpenCode,
        "ollama/qwen3-coder-32b",
        "Qwen 3 Coder",
    );
    assert_eq!(qwen.family, ModelFamily::OpenWeightLocal);
    // 50% de 32K sería 16K, pero el piso >=24K evita el colapso de Qwen en 16K (arXiv:2611.05306).
    assert_eq!(qwen.near_window_threshold(Some(32_000)), 24_000);
    assert_eq!(qwen.near_window_threshold(Some(128_000)), 36_000);
    assert!(qwen.handoff_bytes > claude.handoff_bytes);
}

#[test]
fn profile_rebase_respects_family_caps_and_cache_ratios() {
    let claude = CompactionProfile::for_family(ModelFamily::Claude);
    let gemini = CompactionProfile::for_family(ModelFamily::Gemini);
    let qwen = CompactionProfile::for_family(ModelFamily::OpenWeightLocal);

    // 58K totales: dispara NearWindow en Claude (cap 56K), pero preserva caché caliente en Gemini (cap 112K).
    assert_eq!(
        rebase_reason_with_profile([(2_000, 56_000); 2], Some(200_000), claude),
        Some(RebaseReason::NearWindow)
    );
    assert_eq!(
        rebase_reason_with_profile([(2_000, 56_000); 2], Some(1_000_000), gemini),
        None
    );
    assert_eq!(
        rebase_reason_with_profile([(2_000, 112_000); 2], Some(1_000_000), gemini),
        Some(RebaseReason::NearWindow)
    );
    // Qwen nunca compacta por debajo del piso de 24K.
    assert_eq!(
        rebase_reason_with_profile([(15_000, 5_000); 2], Some(32_000), qwen),
        None
    );
    assert_eq!(
        rebase_reason_with_profile([(14_000, 22_000); 2], Some(128_000), qwen),
        Some(RebaseReason::NearWindow)
    );
}

#[test]
fn open_weight_handoff_is_richer_and_reversible_snapshot_is_referenced() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let long_reply = "Detalle técnico clave sobre el refactor del router y locks WAL. ".repeat(40);
    let prev_reply = "Implementación previa de métricas de caché y validaciones. ".repeat(30);
    let history = [
        user("Objetivo inicial: migrar compactación a perfiles por familia"),
        user("Nunca rompas compatibilidad con Windows sin ventana cmd"),
        user("Siempre guarda snapshot antes de compactar"),
        HistoryTurn {
            user: false,
            text: &prev_reply,
            error: None,
            edited_file: Some("crates/runtime/src/compact_context/profile.rs"),
        },
        user("Revisa también handoff para Qwen"),
        user("Añade tests unitarios completos"),
        HistoryTurn {
            user: false,
            text: &long_reply,
            error: None,
            edited_file: Some("crates/runtime/src/compact_context/handoff.rs"),
        },
    ];

    let snap = write_pre_compact_snapshot_in(tmp.path(), "42", "Compaction PR", None, &history)
        .expect("snapshot written");
    let snap_content = std::fs::read_to_string(&snap).expect("read snapshot");
    assert!(snap_content.contains("Cockpit Pre-Compaction Transcript"));
    assert!(snap_content.contains("Nunca rompas compatibilidad"));
    assert!(snap_content.contains(long_reply.trim()));

    let claude = CompactionProfile::for_family(ModelFamily::Claude);
    let qwen = CompactionProfile::for_family(ModelFamily::OpenWeightLocal);

    let cap_claude = build_rebase_handoff_with_profile(
        &history,
        &["crates/runtime/src/compact_context/handoff.rs"],
        "continúa",
        None,
        claude,
        Some(&snap),
    );
    let cap_qwen = build_rebase_handoff_with_profile(
        &history,
        &["crates/runtime/src/compact_context/handoff.rs"],
        "continúa",
        None,
        qwen,
        Some(&snap),
    );

    assert!(cap_claude.text.contains("TRANSCRIPT: "));
    assert!(cap_qwen.text.contains("TRANSCRIPT: "));
    assert!(
        cap_qwen.text.len() > cap_claude.text.len(),
        "open-weight handoff should preserve richer context ({} vs {})",
        cap_qwen.text.len(),
        cap_claude.text.len()
    );
}
