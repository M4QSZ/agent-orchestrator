//! Pruebas de integración para las mejoras predictivas `$0` (sin IA local):
//! aislamiento estricto ES/EN, contexto vivo de conversación (`tools`/adjuntos/bloques),
//! skip-grams/triggers temáticos, LM aislado por proyecto y SymSpell distancia 2.

use std::collections::HashSet;

use orchestrator_runtime::autocomplete_usage::{
    AutocompleteUsage, complete_word_in_context, curated_fallback_suggestion,
    detect_draft_prefer_spanish, is_likely_english_only_word, is_likely_english_prose,
};
use orchestrator_runtime::predictive::base_ngrams::predict_base_ngram_candidates;
use orchestrator_runtime::predictive::lm::triggers::TriggerIndex;
use orchestrator_runtime::predictive::{
    BilingualLm, Lang, SessionCache, TurnPredictionIndex, TurnPredictionInput,
    autocorrect_committed_word, suggestion_violates_language,
};

#[test]
fn strict_es_en_isolation_blocks_leaks_and_preserves_code_and_cli() {
    let syms = vec!["render_composer_card".to_string()];
    let files = vec!["crates/ui/src/app/pipeline.rs".to_string()];

    // Bloques de inglés nunca deben colarse en español.
    assert!(suggestion_violates_language("revisa los ", "changes in this file", true, &syms, &files));
    assert!(suggestion_violates_language("config", "uration", true, &syms, &files));
    assert!(suggestion_violates_language("no, ", "instead ", true, &syms, &files));
    assert!(suggestion_violates_language("ver ", "files", true, &syms, &files));
    assert!(curated_fallback_suggestion("debug ", true).is_none());
    assert!(is_likely_english_only_word("working"));
    assert!(is_likely_english_prose("changes"));

    // Español + archivos + símbolos + CLI permitidos.
    assert!(!suggestion_violates_language("revisa los ", "cambios en pipeline.rs", true, &syms, &files));
    assert!(!suggestion_violates_language("corre ", "cargo test y verifica", true, &syms, &files));
    assert!(!suggestion_violates_language("arregla el bug en ", "render_composer_card", true, &syms, &files));
    assert!(!suggestion_violates_language("config", "uración", true, &syms, &files));
    assert_eq!(complete_word_in_context("revisa la config", "configuration working", true, false).as_deref(), Some("uración"));

    // Inglés puro sigue detectándose y bloqueando prosa española.
    assert!(!detect_draft_prefer_spanish("please fix the ", "", true));
    assert!(suggestion_violates_language("fix the ", "archivo principal", false, &syms, &files));
    assert!(!suggestion_violates_language("fix the ", "changes in pipeline.rs", false, &syms, &files));
}

#[test]
fn live_conversation_tools_attachments_fences_and_user_turns_are_indexed() {
    let idx = TurnPredictionIndex::build(&TurnPredictionInput {
        last_ai_markdown: "Revisé el flujo:\n```rust\npub fn compute_live_signal() {}\n```".into(),
        tool_activities: vec![
            ("fs_read_range".into(), "crates/runtime/src/predictive/lang_guard.rs L1-80".into()),
            ("run_command".into(), "cargo test -p orchestrator-runtime --lib predictive".into()),
        ],
        attachment_paths: vec!["C:\\dev\\notes\\design_spec.md".into()],
        recent_user_texts: vec!["revisa también pipeline.rs y el símbolo custom_live_handler".into()],
        prefer_spanish_ui: true,
        ..Default::default()
    });

    assert!(idx.recent_files.iter().any(|f| f.ends_with("lang_guard.rs")));
    assert!(idx.recent_files.iter().any(|f| f.ends_with("design_spec.md")));
    assert!(idx.recent_files.iter().any(|f| f.ends_with("pipeline.rs")));
    assert!(idx.backtick_symbols.iter().any(|s| s == "compute_live_signal"));
    assert!(idx.backtick_symbols.iter().any(|s| s == "custom_live_handler"));
    assert!(idx.last_cmd.as_deref().is_some_and(|c| c.starts_with("cargo test")));
}

#[test]
fn project_lm_skip_grams_base_multicands_and_clean_session_cache() {
    let mut lm = BilingualLm::default();
    let now = 1_750_000_000;
    for _ in 0..4 {
        lm.observe_user_prompt_in_project("compila el shader de escultura", "/proj/inertia", true, now);
        lm.observe_user_prompt_in_project("compila el binario de gpui", "/proj/cockpit", true, now);
    }
    let p_inertia = lm.predict_in_project("compila el ", "/proj/inertia", None, true).expect("inertia");
    let p_cockpit = lm.predict_in_project("compila el ", "/proj/cockpit", None, true).expect("cockpit");
    assert!(p_inertia.suffix.starts_with("shader"), "got {p_inertia:?}");
    assert!(p_cockpit.suffix.starts_with("binario"), "got {p_cockpit:?}");

    // Caché en español descarta prosa inglesa del asistente pero preserva archivos/símbolos.
    let user_es = vec!["revisa el estado de pipeline.rs".to_string()];
    let ai_en = vec!["Please check the working changes in pipeline.rs and missing files.".to_string()];
    let cache = SessionCache::from_thread_turns(&user_es, &ai_en, Lang::Es);
    assert!(!cache.unigrams.contains_key("working") && !cache.unigrams.contains_key("changes"));
    assert!(cache.unigrams.contains_key("pipeline.rs"));

    // Skip-grams / triggers recuerdan el tema aunque haya palabras intermedias.
    let mut trig = TriggerIndex::default();
    let toks: Vec<(String, String)> = [
        "arregla", "el", "bug", "de", "latencia", "en", "pipeline.rs", "con", "tests",
    ]
    .iter()
    .map(|s| ((*s).to_string(), (*s).to_string()))
    .collect();
    trig.observe_tokens(&toks, 1.0);
    trig.observe_tokens(&toks, 1.0);
    let ctx: Vec<String> = ["arregla", "el", "bug", "raro", "que", "sale", "en"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert!(trig.topic_boost(&ctx, "pipeline.rs") > 0.01);

    // Multi-candidatos base ES/EN.
    let base_es = predict_base_ngram_candidates("voy a ", true, 4);
    assert!(base_es.len() >= 2, "expected multiple ES base candidates, got {base_es:?}");
    let base_en = predict_base_ngram_candidates("going to ", false, 4);
    assert!(!base_en.is_empty(), "expected EN base candidates");

    // AutocompleteUsage wiring con project_dir.
    let mut usage = AutocompleteUsage::default();
    for _ in 0..3 {
        usage.record_phrase_at("optimiza el renderizado de mallas", "/proj/inertia", now);
    }
    let pred = usage.predict_bilingual_lm_in_project("optimiza el ", "/proj/inertia", &[], "", true);
    assert!(pred.as_ref().is_some_and(|p| p.suffix.starts_with("renderizado")), "got {pred:?}");
}

#[test]
fn symspell_distance2_and_strict_es_en_autocorrect() {
    let ignored = HashSet::new();
    // Modo español nunca autocorrige a prosa inglesa.
    let teh_es = autocorrect_committed_word("mira teh ", 9, true, &[], &ignored);
    assert!(teh_es.as_ref().is_none_or(|m| m.replacement != "the"), "got {teh_es:?}");
    let wroking_es = autocorrect_committed_word("esto wroking ", 13, true, &[], &ignored);
    assert!(wroking_es.as_ref().is_none_or(|m| m.replacement != "working"), "got {wroking_es:?}");

    // Préstamo dev compartido sigue corrigiéndose en español.
    let buts = autocorrect_committed_word("estos buts ", 11, true, &[], &ignored).expect("buts");
    assert_eq!(buts.replacement, "bugs");

    // SymSpell distancia 2 en español e inglés.
    let es_d2 = autocorrect_committed_word("revisa la confguracon ", 22, true, &[], &ignored)
        .expect("expected ES distance-2 fix");
    assert_eq!(es_d2.replacement, "configuración");

    let en_d2 = autocorrect_committed_word("improve perfroance ", 19, false, &[], &ignored)
        .expect("expected EN distance-2 fix");
    assert_eq!(en_d2.replacement, "performance");
}
