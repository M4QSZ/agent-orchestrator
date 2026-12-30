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

#[test]
fn clean_lexicons_contractions_profanity_and_rank_aware_lang_guard() {
    use orchestrator_runtime::predictive::{
        en_lexicon, es_lexicon, is_english_only_prose_word, is_spanish_only_prose_word,
        predict_base_ngram,
    };

    // Rank-aware lang_guard catches cross-language contamination cleanly.
    assert!(suggestion_violates_language("check the ", "hola mundo gracias", false, &[], &[]));
    for w in ["told", "guy", "lot", "being", "came", "days", "wonder"] {
        assert!(is_english_only_prose_word(w), "expected EN-only: {w}");
    }
    for w in ["hola", "gracias", "eso", "casa", "noche", "mundo", "buenos"] {
        assert!(is_spanish_only_prose_word(w), "expected ES-only: {w}");
    }

    // Broken EN contraction fragments purged & real contractions injected.
    for frag in ["don", "didn", "doesn", "isn", "wouldn", "couldn", "shouldn", "aren"] {
        assert!(!en_lexicon::is_known_english_word(frag), "fragment still in en_vocab: {frag}");
    }
    for contr in ["don't", "didn't", "doesn't", "isn't", "wouldn't", "couldn't", "shouldn't", "aren't", "that's", "you're", "it's", "can't", "won't"] {
        assert!(en_lexicon::is_known_english_word(contr), "missing contraction in en_vocab: {contr}");
    }
    for bad in ["qúe", "cúando", "órden", "fuck", "shit", "bitch"] {
        assert!(!es_lexicon::has_exact_spanish_word(bad), "dirty word in es_vocab: {bad}");
    }
    for bad_en in ["fuck", "fucking", "shit", "bitch", "wilson", "donna"] {
        assert!(!en_lexicon::is_known_english_word(bad_en), "dirty word in en_vocab: {bad_en}");
    }

    // Direct completion & n-gram regression checks.
    assert_eq!(complete_word_in_context("i don", "", false, false).as_deref(), Some("'t"));
    assert_eq!(complete_word_in_context("we aren", "", false, false).as_deref(), Some("'t"));
    assert_ne!(complete_word_in_context("the bue", "", false, false).as_deref(), Some("nos"));
    assert_ne!(complete_word_in_context("el won", "", true, false).as_deref(), Some("der"));
    assert_ne!(complete_word_in_context("check the fuc", "", false, false).as_deref(), Some("king"));
    assert_ne!(complete_word_in_context("this is a bit", "", false, false).as_deref(), Some("ch"));
    assert_ne!(complete_word_in_context("tomorrow it wil", "", false, false).as_deref(), Some("son"));
    for prompt in ["don't ", "didn't ", "that's ", "you're ", "add an "] {
        assert!(predict_base_ngram(prompt, false).is_some(), "silent base_ngram for `{prompt}`");
    }
    assert_eq!(predict_base_ngram("i woul", false).as_deref(), Some("d like to"));
    assert_eq!(predict_base_ngram("we shoul", false).as_deref(), Some("d check this"));
}

#[test]
fn language_detection_handles_short_cues_cognates_and_greetings() {
    for en in ["I am ", "it is ", "hi ", "hello ", "didn't ", "it's ", "you're ", "that's "] {
        assert!(!detect_draft_prefer_spanish(en, "", true), "EN misdetected as ES: `{en}`");
    }
    for es in ["hola ", "gracias ", "perfecto ", "oye ", "lee ", "soy ", "era ", "son "] {
        assert!(detect_draft_prefer_spanish(es, "", false), "ES misdetected as EN: `{es}`");
    }
    // Cognates must not flip EN UI to ES.
    for cog in ["compil", "optimi", "refact"] {
        assert!(!detect_draft_prefer_spanish(cog, "", false), "cognate flipped EN UI: `{cog}`");
    }
    // Short greetings resist opposite-language AI reply.
    assert!(detect_draft_prefer_spanish("hola", "Please check the changes and verify.", true));
    assert!(!detect_draft_prefer_spanish("hello", "Revisa los cambios para verificar.", false));
}

#[test]
fn lm_sanitizes_display_trims_dangling_ends_filters_logs_and_is_deterministic() {
    use orchestrator_runtime::predictive::trim_dangling_ghost_end;

    let mut lm = BilingualLm::default();
    let now = 1_800_000_000;
    for _ in 0..4 {
        lm.observe_user_prompt("arregla el plan para tenerlo listo", true, now);
    }
    // Corrupt grave accent and stray diacritic must NEVER pollute display.
    lm.observe_user_prompt("arregla el plan pàra cockpit´", true, now);
    let para_id = lm.es.lookup("para").unwrap();
    assert_eq!(lm.es.word_display(para_id), "para");
    let cock_id = lm.es.lookup("cockpit").unwrap();
    assert_eq!(lm.es.word_display(cock_id), "cockpit");

    // ALLCAPS non-acronyms lowercased, acronyms kept.
    lm.observe_user_prompt("please FIX the API error now", false, now);
    assert_eq!(lm.en.word_display(lm.en.lookup("fix").unwrap()), "fix");
    assert_eq!(lm.en.word_display(lm.en.lookup("api").unwrap()), "API");

    // OAuth/error logs ignored by ingest.
    let n = lm.observe_user_prompt("authenticate OAuth session expired and could not retry", false, now);
    assert_eq!(n, 0);

    // Dangling ends trimmed on short and long suffixes.
    assert_eq!(trim_dangling_ghost_end("eso y"), "eso");
    assert_eq!(trim_dangling_ghost_end("el diseño de"), "el diseño");
    assert_eq!(trim_dangling_ghost_end("changes and what those"), "changes");

    // Determinism on tied candidates.
    let mut tie_lm = BilingualLm::default();
    for _ in 0..3 {
        tie_lm.observe_user_prompt("what is alpha now", false, now);
        tie_lm.observe_user_prompt("what is beta now", false, now);
    }
    let first = tie_lm.predict("what is ", None, false).map(|p| p.suffix);
    for _ in 0..10 {
        assert_eq!(tie_lm.predict("what is ", None, false).map(|p| p.suffix), first);
    }
}

#[test]
fn es_en_grammar_esta_subjunctive_modals_articles_passives_and_allcaps() {
    use orchestrator_runtime::autocomplete_usage::suggest_bilingual_continuation;
    use orchestrator_runtime::predictive::{
        PredictiveStyleProfile, SuggestionTier, english_grammar_score, inflect_partial_verb,
        predict_base_ngram, spanish_grammar_score,
    };

    // Unaccented `esta` in verb context vs bare demonstrative.
    assert!(spanish_grammar_score(Some("no"), "esta", "funcionando") > 0);
    assert!(spanish_grammar_score(Some("servidor"), "esta", "corriendo") > 0);
    assert_eq!(inflect_partial_verb(Some("no"), "esta", "func", true).as_deref(), Some("ionando"));
    assert_eq!(inflect_partial_verb(Some("servidor"), "esta", "corr", true).as_deref(), Some("iendo"));
    assert_eq!(predict_base_ngram("no esta func", true).as_deref(), Some("ionando"));

    // Continuation grammar guard blocks "la sistema" and "ellos quiero".
    assert!(suggest_bilingual_continuation("la sist", "", true, false).is_none_or(|s| !s.starts_with("ema")));
    assert!(suggest_bilingual_continuation("ellos quie", "", true, false).is_none_or(|s| !s.starts_with("ro")));

    // ES subjunctive & finite verbs after determiner.
    assert!(spanish_grammar_score(Some("quiero"), "que", "funciona") <= -100);
    assert!(spanish_grammar_score(Some("de"), "que", "fallar") <= -100);
    assert_eq!(inflect_partial_verb(Some("de"), "que", "fall", true).as_deref(), Some("e"));
    assert!(spanish_grammar_score(None, "la", "probaría") <= -100);

    // EN articles, plurals, modals, passives, contractions & ALLCAPS.
    assert!(english_grammar_score(None, "a", "European") > 0);
    assert!(english_grammar_score(None, "an", "European") <= -100);
    assert!(english_grammar_score(None, "a", "umbrella") <= -100);
    assert!(english_grammar_score(None, "a", "array") <= -100);
    assert!(english_grammar_score(None, "a", "errand") <= -100);
    assert!(english_grammar_score(None, "this", "filters") <= -100);
    assert!(english_grammar_score(None, "this", "works") > 0);
    assert!(english_grammar_score(Some("can"), "you", "fixing") <= -100);
    assert!(english_grammar_score(Some("do"), "i", "will") <= -100);
    assert!(english_grammar_score(None, "is", "set") > 0);
    assert!(english_grammar_score(None, "was", "run") > 0);
    assert!(english_grammar_score(None, "is", "read") > 0);
    assert!(english_grammar_score(None, "it's", "work") <= -100);
    assert!(english_grammar_score(None, "we're", "working") > 0);
    assert_eq!(inflect_partial_verb(None, "it's", "work", false).as_deref(), Some("ing"));
    assert_eq!(
        PredictiveStyleProfile::default().adapt_suffix_casing(
            "REVIEW THE CH",
            "anges",
            SuggestionTier::DomainWord,
        ),
        "ANGES"
    );
}

#[test]
fn autocorrect_contractions_es_accents_dev_crates_and_calibrated_tiers() {
    use orchestrator_runtime::predictive::TierCalibrationEntry;

    let ignored = HashSet::new();
    for (input, want) in [
        ("i dont ", "don't"),
        ("it doesnt ", "doesn't"),
        ("he didnt ", "didn't"),
        ("this isnt ", "isn't"),
        ("i cant ", "can't"),
        ("it wont ", "won't"),
        ("im ", "I'm"),
        ("thats ", "that's"),
        ("lets ", "let's"),
        ("a seperate ", "separate"),
        ("it definately ", "definitely"),
        ("error occured ", "occurred"),
        ("wait untill ", "until"),
        ("the messege ", "message"),
    ] {
        let m = autocorrect_committed_word(input, input.len(), false, &[], &ignored)
            .unwrap_or_else(|| panic!("expected EN autocorrect for `{input}` -> `{want}`"));
        assert_eq!(m.replacement, want, "for `{input}`");
    }
    for (input, want) in [
        ("tambien ", "también"),
        ("despues ", "después"),
        ("todavia ", "todavía"),
        ("el codigo ", "código"),
        ("mas rapido ", "rápido"),
        ("muy facil ", "fácil"),
        ("el modulo ", "módulo"),
        ("la funcion ", "función"),
        ("la solucion ", "solución"),
        ("la version ", "versión"),
    ] {
        let m = autocorrect_committed_word(input, input.len(), true, &[], &ignored)
            .unwrap_or_else(|| panic!("expected ES accent restore for `{input}` -> `{want}`"));
        assert_eq!(m.replacement, want, "for `{input}`");
    }
    for (input, es) in [
        ("usa serde ", true),
        ("usa gpui ", true),
        ("use gpui ", false),
        ("use leptos ", false),
        ("use tokio ", false),
        ("use axum ", false),
    ] {
        assert!(
            autocorrect_committed_word(input, input.len(), es, &[], &ignored).is_none(),
            "dev term must not be autocorrected: `{input}`"
        );
    }

    // Calibrated Beta(2, 9) separates realistic inline acceptance rates (12% vs 28%) without collapsing to -55.
    let strong = TierCalibrationEntry { accepts: 28, rejects: 72, last_updated_secs: 0 };
    let weak = TierCalibrationEntry { accepts: 12, rejects: 88, last_updated_secs: 0 };
    assert!(strong.score_adjustment() > 0, "28% tier should get positive boost, got {}", strong.score_adjustment());
    assert!(weak.score_adjustment() < -15 && weak.score_adjustment() > -55, "12% tier should sit between -55 and -15, got {}", weak.score_adjustment());
}
