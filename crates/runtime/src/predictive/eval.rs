//! Harness offline de evaluación para el pipeline predictivo Stage 0.
//! Mide KSR (Keystroke Savings Rate), Precision@Show y latencia p99 en microsegundos.

use std::time::Instant;

use crate::autocomplete_usage::AutocompleteUsage;
use crate::predictive::{TurnPredictionIndex, TurnPredictionInput, match_template_for_draft};

fn build_fixture_usage(now: u64) -> AutocompleteUsage {
    let mut u = AutocompleteUsage::default();
    for _ in 0..3 {
        u.record_phrase_at("arregla ota.rs y corre cargo test", "/proj/a", now - 60);
        u.record_phrase_at("arregla composer.rs y corre cargo test", "/proj/a", now - 30);
        u.record_phrase_at("revisa los cambios y verifica con cargo test", "/proj/a", now - 10);
    }
    u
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
    assert!(
        p99_us < 5_000,
        "Stage 0 lookup p99 too slow: {p99_us} us"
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
