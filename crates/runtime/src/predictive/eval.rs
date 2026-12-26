//! Harness offline de evaluación para el pipeline predictivo Stage 0.
//! Mide KSR (Keystroke Savings Rate), Precision@Show y latencia p99 en microsegundos,
//! cubriendo plantillas multi-candidato, entidades de workspace y menciones `@`.

use std::collections::HashMap;
use std::time::Instant;

use crate::autocomplete_usage::{AutocompleteUsage, PhraseEntry};
use crate::predictive::{
    EntityKind, MentionEntity, TurnPredictionIndex, TurnPredictionInput, WorkspaceEntityIndex,
    detect_entity_cue, extract_template_pattern_with_known, match_template_for_draft,
};

fn build_fixture_usage(now: u64) -> AutocompleteUsage {
    let mut u = AutocompleteUsage::default();
    for _ in 0..3 {
        u.record_phrase_at("arregla ota.rs y corre cargo test", "/proj/a", now - 60);
        u.record_phrase_at("arregla composer.rs y corre cargo test", "/proj/a", now - 30);
        u.record_phrase_at(
            "revisa los cambios y verifica con cargo test",
            "/proj/a",
            now - 10,
        );
    }
    u
}

fn build_rich_entity_index() -> WorkspaceEntityIndex {
    let mut entities = vec![
        MentionEntity {
            kind: EntityKind::Repo,
            id: "orchestrator-runtime".into(),
            label: "orchestrator-runtime".into(),
            detail: "crate · crates/runtime".into(),
            path_or_ref: "crates/runtime".into(),
            aliases: vec!["runtime".into()],
            boost: 20,
        },
        MentionEntity {
            kind: EntityKind::Project,
            id: "inertia-engine".into(),
            label: "inertia-engine".into(),
            detail: "C:/dev/inertia-engine".into(),
            path_or_ref: "C:/dev/inertia-engine".into(),
            aliases: vec!["inertia".into()],
            boost: 24,
        },
        MentionEntity {
            kind: EntityKind::Skill,
            id: "caveman".into(),
            label: "caveman".into(),
            detail: "Terse mode".into(),
            path_or_ref: "caveman".into(),
            aliases: vec!["brief".into()],
            boost: 22,
        },
        MentionEntity {
            kind: EntityKind::Skill,
            id: "token-saver".into(),
            label: "token-saver".into(),
            detail: "Ultra low token workflow".into(),
            path_or_ref: "token-saver".into(),
            aliases: vec![],
            boost: 18,
        },
        MentionEntity {
            kind: EntityKind::Branch,
            id: "feat/predictive-v2".into(),
            label: "feat/predictive-v2".into(),
            detail: "git branch".into(),
            path_or_ref: "feat/predictive-v2".into(),
            aliases: vec!["predictive".into()],
            boost: 19,
        },
        MentionEntity {
            kind: EntityKind::Branch,
            id: "main".into(),
            label: "main".into(),
            detail: "git branch".into(),
            path_or_ref: "main".into(),
            aliases: vec![],
            boost: 12,
        },
        MentionEntity {
            kind: EntityKind::Bridge,
            id: "roblox-studio".into(),
            label: "Roblox Studio".into(),
            detail: "MCP bridge".into(),
            path_or_ref: "roblox-studio".into(),
            aliases: vec!["roblox".into()],
            boost: 21,
        },
        MentionEntity {
            kind: EntityKind::Model,
            id: "claude-sonnet-5-5".into(),
            label: "Claude Sonnet 5.5".into(),
            detail: "Anthropic".into(),
            path_or_ref: "claude-sonnet-5-5".into(),
            aliases: vec!["sonnet".into()],
            boost: 16,
        },
        MentionEntity {
            kind: EntityKind::Preset,
            id: "canva-studio".into(),
            label: "Canva Studio".into(),
            detail: "Preset".into(),
            path_or_ref: "canva-studio".into(),
            aliases: vec!["canva".into()],
            boost: 14,
        },
        MentionEntity {
            kind: EntityKind::Thread,
            id: "thr-99".into(),
            label: "Upgrade predictive engine".into(),
            detail: "Recent chat".into(),
            path_or_ref: "thr-99".into(),
            aliases: vec![],
            boost: 11,
        },
        MentionEntity {
            kind: EntityKind::Peer,
            id: "linux-builder".into(),
            label: "Linux Builder".into(),
            detail: "LAN peer".into(),
            path_or_ref: "linux-builder".into(),
            aliases: vec!["builder".into()],
            boost: 15,
        },
        MentionEntity {
            kind: EntityKind::Symbol,
            id: "suggest_inline_entity".into(),
            label: "suggest_inline_entity".into(),
            detail: "crates/runtime/src/predictive/entities.rs".into(),
            path_or_ref: "crates/runtime/src/predictive/entities.rs#suggest_inline_entity".into(),
            aliases: vec![],
            boost: 17,
        },
    ];
    // Add synthetic background entities to stress latency under realistic workspace size.
    for i in 0..80 {
        entities.push(MentionEntity {
            kind: EntityKind::Symbol,
            id: format!("helper_symbol_fn_{i:02}"),
            label: format!("helper_symbol_fn_{i:02}"),
            detail: format!("crates/runtime/src/mod_{i:02}.rs"),
            path_or_ref: format!("crates/runtime/src/mod_{i:02}.rs#helper_symbol_fn_{i:02}"),
            aliases: Vec::new(),
            boost: 4,
        });
    }
    WorkspaceEntityIndex {
        entities,
        repo_commands: vec![
            "cargo test -p orchestrator-runtime".into(),
            "cargo check -p orchestrator-ui".into(),
        ],
    }
}

#[test]
fn stage0_offline_eval_meets_ksr_and_latency_budget() {
    let now = 1_800_000_000u64;
    let usage = build_fixture_usage(now);
    let idx = TurnPredictionIndex::build(&TurnPredictionInput {
        last_ai_markdown: "Actualicé `predict_ghost_suggestion_with_tier` y la telemetría.".into(),
        modified_files: vec!["crates/ui/src/app/sidebar.rs".into()],
        terminal_tail: "running: cargo check".into(),
        prefer_spanish_ui: true,
        ..Default::default()
    });

    // Prompts a evaluar: incluye caso nuevo generalizado por Slot-Template (`sidebar.rs` nunca visto).
    let targets = [
        "arregla sidebar.rs y corre cargo check",
        "revisa los cambios y verifica con cargo test",
        "arregla ota.rs y corre cargo test",
    ];
    let fractions = [0.25f32, 0.50, 0.75];

    let mut total_remaining_chars = 0usize;
    let mut saved_chars = 0usize;
    let mut shown = 0usize;
    let mut exact_hits = 0usize;
    let mut latencies_us: Vec<u128> = Vec::new();

    for target in targets {
        let chars: Vec<char> = target.chars().collect();
        for &frac in &fractions {
            let cut = ((chars.len() as f32) * frac).ceil() as usize;
            let draft: String = chars[..cut].iter().collect();
            let expected: String = chars[cut..].iter().collect();
            total_remaining_chars += expected.chars().count();

            let fq = crate::autocomplete_usage::fold_spanish(&draft);
            let t0 = Instant::now();
            let pred = usage
                .best_phrase_match_min_count(&fq, draft.chars().count(), "/proj/a", now, 2)
                .map(|(_, s)| s)
                .or_else(|| {
                    match_template_for_draft(&usage.templates, &draft, &idx, "/proj/a", now)
                        .map(|(_, s)| s)
                });
            latencies_us.push(t0.elapsed().as_micros());

            if let Some(sfx) = pred {
                shown += 1;
                if sfx == expected {
                    exact_hits += 1;
                    saved_chars += expected.chars().count();
                }
            }
        }
    }

    latencies_us.sort_unstable();
    let p99_us = latencies_us
        .get((latencies_us.len() * 99) / 100)
        .copied()
        .unwrap_or(0);
    let ksr = (saved_chars as f32) / (total_remaining_chars.max(1) as f32);
    let precision = (exact_hits as f32) / (shown.max(1) as f32);

    assert!(
        ksr >= 0.50,
        "expected KSR >= 0.50 on fixture suite, got {ksr:.2}"
    );
    assert!(
        precision >= 0.75,
        "expected Precision@Show >= 0.75, got {precision:.2}"
    );
    // Holgado en CI/debug builds (< 5 ms), típicamente < 0.1 ms en release.
    assert!(p99_us < 5_000, "Stage 0 lookup p99 too slow: {p99_us} us");
}

#[test]
fn entity_inline_at_search_and_multicandidate_templates_meet_latency_budget() {
    let entity_idx = build_rich_entity_index();
    let now = 1_800_000_000u64;

    // 1. Verify ES + EN cue detection
    assert_eq!(detect_entity_cue("proyecto", "en el proyecto"), Some(EntityKind::Project));
    assert_eq!(detect_entity_cue("crate", "en el crate"), Some(EntityKind::Repo));
    assert_eq!(detect_entity_cue("usa", "usa la skill"), Some(EntityKind::Skill));
    assert_eq!(detect_entity_cue("checkout", "haz checkout"), Some(EntityKind::Branch));
    assert_eq!(detect_entity_cue("puente", "activa el puente"), Some(EntityKind::Bridge));
    assert_eq!(detect_entity_cue("delega", "delega a"), Some(EntityKind::Model));
    assert_eq!(detect_entity_cue("perfil", "cambia al perfil"), Some(EntityKind::Preset));
    assert_eq!(detect_entity_cue("hilo", "revisa el hilo"), Some(EntityKind::Thread));
    assert_eq!(detect_entity_cue("offload", "haz offload"), Some(EntityKind::Peer));
    assert_eq!(detect_entity_cue("carpeta", "abre la carpeta"), Some(EntityKind::Directory));

    // 2. Verify inline entity predictions (cue + partial + free-form)
    assert_eq!(
        entity_idx
            .suggest_inline_entity("en el proyecto ", "en el proyecto", "", true)
            .map(|(_, s)| s)
            .as_deref(),
        Some("inertia-engine")
    );
    assert_eq!(
        entity_idx
            .suggest_inline_entity("usa la skill tok", "usa la skill tok", "tok", false)
            .map(|(_, s)| s)
            .as_deref(),
        Some("en-saver")
    );
    assert_eq!(
        entity_idx
            .suggest_inline_entity("en la rama feat/", "en la rama feat/", "feat/", false)
            .map(|(_, s)| s)
            .as_deref(),
        Some("predictive-v2")
    );
    assert_eq!(
        entity_idx
            .suggest_inline_entity("activa el mcp rob", "activa el mcp rob", "rob", false)
            .map(|(_, s)| s)
            .as_deref(),
        Some("lox-studio")
    );
    assert_eq!(
        entity_idx
            .suggest_inline_entity("delega a cla", "delega a cla", "cla", false)
            .map(|(_, s)| s)
            .as_deref(),
        Some("ude-sonnet-5-5")
    );
    assert_eq!(
        entity_idx
            .suggest_inline_entity(
                "revisa suggest_inline_",
                "revisa suggest_inline_",
                "suggest_inline_",
                false
            )
            .map(|(_, s)| s)
            .as_deref(),
        Some("entity")
    );

    // 3. Verify `@` mention search (prefixed & unprefixed)
    assert_eq!(
        entity_idx.search_at_entities("repo:orch", 5)[0].1.id,
        "orchestrator-runtime"
    );
    assert_eq!(
        entity_idx.search_at_entities("skill:cav", 5)[0].1.id,
        "caveman"
    );
    assert_eq!(
        entity_idx.search_at_entities("branch:feat", 5)[0].1.id,
        "feat/predictive-v2"
    );
    assert_eq!(
        entity_idx.search_at_entities("mcp:rob", 5)[0].1.id,
        "roblox-studio"
    );
    assert_eq!(
        entity_idx.search_at_entities("#suggest_in", 5)[0].1.id,
        "suggest_inline_entity"
    );
    assert_eq!(
        entity_idx.search_at_entities("inertia", 5)[0].1.id,
        "inertia-engine"
    );

    // 4. Multi-candidate templates (2nd modified file + repo slot + skill slot)
    let repo_pat = extract_template_pattern_with_known(
        "aplica caveman en inertia-engine y corre cargo test",
        &["inertia-engine".into()],
        &["caveman".into()],
        &[],
        &[],
    )
    .expect("pattern with repo and skill");
    assert_eq!(repo_pat, "aplica {SKILL} en {REPO} y corre {CMD}");

    let mut templates = HashMap::new();
    templates.insert(
        "arregla {file} y corre {cmd}".into(),
        PhraseEntry {
            text: "arregla {FILE} y corre {CMD}".into(),
            count: 3,
            last_used_secs: now - 5,
            project_dir: "/proj/a".into(),
            dismiss_count: 0,
        },
    );
    templates.insert(
        repo_pat.to_ascii_lowercase(),
        PhraseEntry {
            text: repo_pat,
            count: 3,
            last_used_secs: now - 5,
            project_dir: "/proj/a".into(),
            dismiss_count: 0,
        },
    );

    let turn_idx = TurnPredictionIndex::build(&TurnPredictionInput {
        modified_files: vec![
            "crates/ui/src/app/composer.rs".into(),
            "crates/ui/src/app/state.rs".into(),
        ],
        terminal_tail: "cargo test".into(),
        repo_names: vec!["agent-orchestrator".into(), "inertia-engine".into()],
        skill_names: vec!["caveman".into(), "token-saver".into()],
        ..Default::default()
    });

    assert_eq!(
        match_template_for_draft(&templates, "arregla st", &turn_idx, "/proj/a", now)
            .map(|(_, s)| s)
            .as_deref(),
        Some("ate.rs y corre cargo test")
    );
    assert_eq!(
        match_template_for_draft(
            &templates,
            "aplica token-saver en ine",
            &turn_idx,
            "/proj/a",
            now
        )
        .map(|(_, s)| s)
        .as_deref(),
        Some("rtia-engine y corre cargo test")
    );

    // 5. Latency check (p99 < 5 ms across 100 mixed lookups)
    let mut latencies_us: Vec<u128> = Vec::with_capacity(100);
    for i in 0..100 {
        let t0 = Instant::now();
        match i % 4 {
            0 => {
                let _ = entity_idx.suggest_inline_entity("en el proyecto ", "en el proyecto", "", true);
            }
            1 => {
                let _ = entity_idx.suggest_inline_entity("revisa helper_sym", "revisa helper_sym", "helper_sym", false);
            }
            2 => {
                let _ = entity_idx.search_at_entities("#helper_symbol_fn_4", 8);
            }
            _ => {
                let _ = match_template_for_draft(&templates, "arregla st", &turn_idx, "/proj/a", now);
            }
        }
        latencies_us.push(t0.elapsed().as_micros());
    }
    latencies_us.sort_unstable();
    let p99_us = latencies_us[(latencies_us.len() * 99) / 100];
    assert!(
        p99_us < 5_000,
        "Predictive entity + template p99 too slow: {p99_us} us"
    );
}

#[test]
fn entropy_guard_stops_chaining_on_ambiguous_continuations() {
    let now = 1_800_000_000u64;
    let mut u = AutocompleteUsage::default();
    // 5 continuaciones equiprobables después de "revisa " -> entropía log2(5) ~= 2.32 bits > 1.85.
    for w in ["alpha", "beta", "gamma", "delta", "epsilon"] {
        for _ in 0..2 {
            u.record_phrase_at(&format!("inicio revisa {w} final"), "/proj/a", now);
        }
    }
    let pred = u.predict_next_phrase("inicio ", now).unwrap_or_default();
    let words: Vec<&str> = pred.split_whitespace().collect();
    // Puede predecir "revisa", pero debe detener el encadenamiento en el paso ambiguo.
    assert!(
        words.len() <= 2,
        "expected entropy guard to cut chain on high-entropy node, got: {pred}"
    );
}
