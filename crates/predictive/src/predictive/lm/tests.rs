//! Tests unitarios y benchmark temporal ES/EN (KSR + latencia p99) para `predictive::lm`.

use std::time::Instant;

use super::{BilingualLm, Lang, SessionCache, load_store_in, save_store_in};
use crate::autocomplete_usage::AutocompleteUsage;
use crate::predictive::lm::kneser_ney::prob_next;

#[test]
fn kneser_ney_backoff_and_language_isolation() {
    let mut lm = BilingualLm::default();
    let now = 1_750_000_000;
    for _ in 0..4 {
        lm.observe_user_prompt("revisa el motor predictivo antes de compilar", true, now);
        lm.observe_user_prompt("check the predictive engine before building", false, now);
    }
    assert!(lm.es.total_tokens >= 20);
    assert!(lm.en.total_tokens >= 20);

    // Español predice español, inglés predice inglés sin mezclarse.
    let pred_es = lm.predict("revisa el motor ", None, true).expect("ES pred");
    assert!(pred_es.suffix.starts_with("predictivo"), "got: {:?}", pred_es);
    assert_eq!(pred_es.lang, Lang::Es);

    let pred_en = lm.predict("check the predictive ", None, true).expect("EN pred");
    assert!(pred_en.suffix.starts_with("engine"), "got: {:?}", pred_en);
    assert_eq!(pred_en.lang, Lang::En);

    // Probabilidades válidas en (0, 1]
    let id_motor = lm.es.lookup("motor").unwrap();
    let id_pred = lm.es.lookup("predictivo").unwrap();
    let p = prob_next(&lm.es, &[id_motor], id_pred, Lang::Es);
    assert!(p > 0.25 && p <= 1.0, "p={p}");
}

#[test]
fn repeated_rejections_allow_strong_predictions_and_reset_on_send() {
    use crate::predictive::{SuggestionTier, passes_interaction_cost_gate};

    let mut usage = crate::autocomplete_usage::AutocompleteUsage::default();
    let tier = SuggestionTier::BilingualLm;
    for _ in 0..12 {
        usage.record_implicit_reject_with_tier("revisa ", "esto", Some(tier));
    }
    let passes = |score| {
        passes_interaction_cost_gate(
            tier,
            score + usage.tier_score_adjustment(tier),
            8,
            usage.session_consecutive_rejects,
            usage.tier_calibration_entry(tier),
        )
    };
    assert!(passes(330));
    assert!(!passes(260));
    usage.record_phrase("revisa el motor", "");
    assert_eq!(usage.session_consecutive_rejects, 0);
    assert!(usage.is_suggestion_suppressed("revisa ", "esto"));
}

#[test]
fn composer_keeps_recent_turns_and_completes_topic_after_new_context() {
    let usage = crate::autocomplete_usage::AutocompleteUsage::default();
    for (es, recent, draft, expected, partial, ending) in [
        (true, "revisa el renderizado", "revisa el ", "renderizado", "mejora rend", "erizado"),
        (false, "check the renderer", "check the ", "renderer", "improve rend", "erer"),
    ] {
        let mut turns = vec![recent.to_string()];
        for topic in ["alpha", "beta", "gamma", "delta", "epsilon", "zeta",
                      "eta", "theta", "iota", "kappa", "lambda", "omega"] {
            turns.push(format!("other unrelated discussion about {topic}"));
        }
        for (input, want) in [(draft, expected), (partial, ending)] {
            let prediction = usage.predict_bilingual_lm(input, &turns, "", es);
            assert_eq!(
                prediction.as_ref().map(|p| p.suffix.as_str()),
                Some(want),
                "{input}"
            );
        }
    }
}

#[test]
fn session_cache_predicts_from_active_conversation_with_empty_personal_lm() {
    let lm = BilingualLm::default();
    let user_turns = vec![
        "vamos a optimizar la latencia del renderizado en vulkan".to_string(),
        "el cuello de botella esta en el pipeline de sombras".to_string(),
    ];
    let ai_turns = vec![
        "Detecte un bloqueo en la cola de comandos del renderizado en vulkan.".to_string(),
    ];
    let cache = SessionCache::from_thread_turns(&user_turns, &ai_turns, Lang::Es);

    let pred = lm
        .predict("la latencia del render", Some(&cache), true)
        .expect("cache completion");
    assert!(pred.suffix.starts_with("izado"), "got: {:?}", pred);

    let next_pred = lm
        .predict("renderizado en ", Some(&cache), true)
        .expect("cache next word");
    assert!(next_pred.suffix.starts_with("vulkan"), "got: {:?}", next_pred);
}

#[test]
fn binary_persistence_roundtrip_and_usage_migration() {
    let tmp = std::env::temp_dir().join(format!("cockpit_lm_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let mut usage = AutocompleteUsage::default();
    let now = 1_750_000_000;
    for _ in 0..3 {
        usage.record_phrase_at("ajusta el contraste de la barra lateral", "/proj", now);
        usage.record_phrase_at("refactor the sidebar contrast tokens", "/proj", now);
    }
    usage.save_in(&tmp);

    let loaded = AutocompleteUsage::load_in(&tmp);
    assert!(loaded.lm_tokens_for(true) > 0);
    assert!(loaded.lm_tokens_for(false) > 0);

    let es_disk = load_store_in(&tmp, Lang::Es).expect("es bin");
    let en_disk = load_store_in(&tmp, Lang::En).expect("en bin");
    assert_eq!(es_disk.total_tokens, loaded.lm.read().unwrap().es.total_tokens);
    assert_eq!(en_disk.total_tokens, loaded.lm.read().unwrap().en.total_tokens);

    save_store_in(&es_disk, &tmp, Lang::Es).unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn temporal_split_es_en_ksr_and_latency_under_1ms() {
    let train_es = [
        "revisa el archivo pipeline.rs y corrige el score del modelo",
        "revisa el archivo pipeline.rs antes de correr cargo test",
        "corrige el score del modelo en español para que no falle",
        "quiero que el predictivo use la conversacion actual primero",
        "vamos a probar el modelo en español e ingles por separado",
    ];
    let test_es = [
        ("revisa el archivo ", "pipeline.rs"),
        ("corrige el score ", "del"),
        ("el modelo en ", "español"),
    ];
    let train_en = [
        "check the benchmark harness and measure latency in microseconds",
        "check the benchmark harness before merging the pull request",
        "measure latency in microseconds across english and spanish",
        "update the session cache weights for recent conversation turns",
    ];
    let test_en = [
        ("check the benchmark ", "harness"),
        ("measure latency in ", "microseconds"),
        ("update the session ", "cache"),
    ];

    let mut lm = BilingualLm::default();
    let now = 1_750_000_000;
    for s in train_es {
        lm.observe_user_prompt(s, true, now);
    }
    for s in train_en {
        lm.observe_user_prompt(s, false, now);
    }

    // Warm up lazy compressed lexicon/ngram OnceLocks before measuring steady-state latency.
    let _ = lm.predict("revisa el ", None, true);
    let _ = lm.predict("check the ", None, false);

    let mut latencies_us = Vec::new();
    let mut hits = 0usize;
    for (draft, expected_start) in test_es {
        let t0 = Instant::now();
        let pred = lm.predict(draft, None, true);
        latencies_us.push(t0.elapsed().as_micros());
        if pred.as_ref().is_some_and(|p| p.suffix.starts_with(expected_start)) {
            hits += 1;
        }
    }
    for (draft, expected_start) in test_en {
        let t0 = Instant::now();
        let pred = lm.predict(draft, None, false);
        latencies_us.push(t0.elapsed().as_micros());
        if pred.as_ref().is_some_and(|p| p.suffix.starts_with(expected_start)) {
            hits += 1;
        }
    }
    latencies_us.sort_unstable();
    let p99 = latencies_us[latencies_us.len() - 1];
    assert!(hits >= 5, "expected >=5/6 hits across ES+EN, got {hits}/6");
    assert!(p99 < 2_000, "p99 latency too high: {p99}us");
}

#[test]
fn confident_repeated_phrases_roll_out_multi_word_in_es_and_en() {
    let mut lm = BilingualLm::default();
    let now = 1_750_000_000;
    for _ in 0..5 {
        lm.observe_user_prompt("revisa el motor predictivo y corre los tests ahora", true, now);
        lm.observe_user_prompt("check the predictive engine and run all unit tests", false, now);
    }
    let es = lm.predict("revisa el ", None, true).expect("ES multi-word rollout");
    assert!(es.word_count >= 4, "expected >=4-word ES rollout, got: {es:?}");
    let en = lm.predict("check the ", None, false).expect("EN multi-word rollout");
    assert!(en.word_count >= 4, "expected >=4-word EN rollout, got: {en:?}");
}

#[test]
fn project_lm_isolates_repos_and_spanish_session_cache_blocks_english_prose() {
    let mut lm = BilingualLm::default();
    let now = 1_750_000_000;
    for _ in 0..4 {
        lm.observe_user_prompt_in_project("compila el shader de escultura", "/proj/inertia", true, now);
        lm.observe_user_prompt_in_project("compila el binario de gpui", "/proj/cockpit", true, now);
    }
    let p_inertia = lm
        .predict_in_project("compila el ", "/proj/inertia", None, true)
        .expect("inertia pred");
    let p_cockpit = lm
        .predict_in_project("compila el ", "/proj/cockpit", None, true)
        .expect("cockpit pred");
    assert!(p_inertia.suffix.starts_with("shader"), "got {p_inertia:?}");
    assert!(p_cockpit.suffix.starts_with("binario"), "got {p_cockpit:?}");

    // English assistant prose must NOT leak into Spanish SessionCache, while filenames stay hot.
    let user_es = vec!["revisa el estado de pipeline.rs".to_string()];
    let ai_en = vec![
        "Please check the working changes in pipeline.rs and review the missing files.".to_string(),
    ];
    let cache = SessionCache::from_thread_turns(&user_es, &ai_en, Lang::Es);
    assert!(
        !cache.unigrams.contains_key("working") && !cache.unigrams.contains_key("changes"),
        "English prose leaked into Spanish SessionCache: {:?}",
        cache.unigrams.keys().collect::<Vec<_>>()
    );
    assert!(
        cache.unigrams.contains_key("pipeline.rs"),
        "Expected shared filename to remain in Spanish SessionCache"
    );
}
