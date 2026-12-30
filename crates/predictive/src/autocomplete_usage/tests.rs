// cockpit-size: Los casos de predicción reutilizan las mismas muestras de uso y comprueban el orden relativo de sugerencias.
use super::*;

#[test]
fn frecency_ranks_frequent_and_recent_above_stale() {
    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    usage.record_slash_at("agenda", now - 86_400 * 40);
    for _ in 0..5 {
        usage.record_slash_at("pin", now - 60);
    }
    usage.record_slash_at("undo", now - 3600);
    assert!(usage.slash_bonus("pin", now) > usage.slash_bonus("undo", now));
    assert!(usage.slash_bonus("undo", now) > usage.slash_bonus("agenda", now));
    assert_eq!(usage.slash_bonus("never-used", now), 0);
}

#[test]
fn phrase_matching_folds_accents_and_persists_roundtrip() {
    let root = std::env::temp_dir().join(format!("ac-usage-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let now = 1_800_000_000u64;

    let mut usage = AutocompleteUsage::default();
    usage.record_phrase_at("Revisión rápida de Blender", "/proj/a", now - 7200);
    for _ in 0..4 {
        usage.record_phrase_at("Revisa el edificio en Blender y Roblox", "/proj/a", now - 30);
    }
    usage.record_file_at("crates\\ui\\src\\app\\sidebar.rs", now - 10);
    usage.save_in(&root);

    let loaded = AutocompleteUsage::load_in(&root);
    assert!(loaded.file_bonus("crates/ui/src/app/sidebar.rs", now) > 0);
    let q = fold_spanish("revisa");
    let (_, suffix) = loaded
        .best_phrase_match(&q, "revisa".chars().count(), "/proj/a", now)
        .expect("should match frequent phrase");
    assert_eq!(suffix, " el edificio en Blender y Roblox");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn similar_phrase_matches_skipped_words_typos_and_partial_last_word() {
    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    usage.record_phrase_at("revisa los errores y corre los tests", "/proj/a", now - 20);
    usage.record_phrase_at("revisa los errores y corre los tests", "/proj/a", now - 10);

    // Skipped word ("los")
    let (_, sfx) = usage
        .suggest_similar_phrase("revisa errores", "/proj/a", now)
        .expect("should match with skipped word");
    assert_eq!(sfx, " y corre los tests");

    // With trailing space -> no double leading space
    let (_, sfx_sp) = usage
        .suggest_similar_phrase("revisa errores ", "/proj/a", now)
        .expect("should match with trailing space");
    assert_eq!(sfx_sp, "y corre los tests");

    // Partial last word after skipped word
    let (_, sfx_part) = usage
        .suggest_similar_phrase("revisa err", "/proj/a", now)
        .expect("should complete partial word + tail");
    assert_eq!(sfx_part, "ores y corre los tests");

    // Typo (transposition / edit distance 1 on >=4 char word)
    let (_, sfx_typo) = usage
        .suggest_similar_phrase("revsia los errores", "/proj/a", now)
        .expect("should tolerate edit distance 1 typo");
    assert_eq!(sfx_typo, " y corre los tests");
}

#[test]
fn similar_phrase_continues_from_mid_phrase_anchor_and_ignores_stopword_anchors() {
    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    usage.record_phrase_at(
        "siempre corre los tests antes de subir al PR",
        "/proj/a",
        now - 10,
    );
    usage.record_phrase_at("el estado de la ventana principal", "/proj/a", now - 5);

    let (_, sfx) = usage
        .suggest_similar_phrase("por favor corre los tests", "/proj/a", now)
        .expect("should anchor on last 3 words mid-phrase");
    assert_eq!(sfx, " antes de subir al PR");

    // Pure stopword 2-word anchor ("de la") should not fire noisy mid-phrase matches
    assert!(
        usage
            .suggest_similar_phrase("cambia algo de la", "/proj/a", now)
            .is_none()
    );
}

#[test]
fn markov_ngram_predicts_next_phrase_and_partial_word_with_trigram_priority() {
    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    for _ in 0..3 {
        usage.record_phrase_at("corre los tests de integracion ahora", "/proj/a", now - 10);
    }
    usage.record_phrase_at("abre los archivos del proyecto", "/proj/a", now - 5);

    // Trigram ("corre los" -> "tests ...") beats bigram ("los" -> "archivos")
    let pred = usage
        .predict_next_phrase("corre los ", now)
        .expect("should predict next phrase after trailing space");
    assert!(
        pred.starts_with("tests de integracion"),
        "expected trigram chain, got: {pred}"
    );

    // Partial word completion after known previous words
    let part = usage
        .predict_next_phrase("corre los te", now)
        .expect("should complete partial word + chain");
    assert!(
        part.starts_with("sts de"),
        "expected partial word completion + chain, got: {part}"
    );

    // Cycle prevention: repeating words should never loop infinitely
    usage.record_phrase_at("alpha beta alpha beta alpha", "/proj/a", now);
    let cyc = usage.predict_next_phrase("alpha ", now).unwrap_or_default();
    assert!(cyc.split_whitespace().count() <= 4);
}

#[test]
fn serde_backwards_compat_and_ngram_memory_caps() {
    let legacy_json = r#"{
        "slash": {"undo": {"count": 2, "last_used_secs": 100}},
        "files": {"src/main.rs": {"count": 1, "last_used_secs": 100}},
        "phrases": {}
    }"#;
    let loaded: AutocompleteUsage =
        serde_json::from_str(legacy_json).expect("legacy JSON must deserialize cleanly");
    assert!(loaded.next_word_bigrams.is_empty());
    assert!(loaded.next_word_trigrams.is_empty());
    assert_eq!(loaded.slash.get("undo").map(|e| e.count), Some(2));

    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    // Feed > MAX_BIGRAM_KEYS distinct words and > MAX_NEXT_WORDS_PER_KEY continuations
    for i in 0..600 {
        let prompt = format!("seedword next{i} tail{i} extra{i}");
        usage.record_phrase_at(&prompt, "/proj", now + i as u64);
    }
    assert!(usage.next_word_bigrams.len() <= MAX_BIGRAM_KEYS);
    assert!(usage.next_word_trigrams.len() <= MAX_TRIGRAM_KEYS);
    if let Some(entries) = usage.next_word_bigrams.get("seedword") {
        assert!(entries.len() <= MAX_NEXT_WORDS_PER_KEY);
    }
}

#[test]
fn markov_predicts_after_single_word_space_and_single_partial_word() {
    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    for _ in 0..3 {
        usage.record_phrase_at("compila el proyecto en release", "/proj/a", now - 10);
    }

    // 1 word + trailing space
    let after_space = usage
        .predict_next_phrase("compila ", now)
        .expect("should predict after 1 word + trailing space");
    assert!(
        after_space.starts_with("el proyecto"),
        "unexpected prediction after 1 word + space: {after_space}"
    );

    // Single partial word >= 2 chars (no space yet)
    let partial = usage
        .predict_next_phrase("comp", now)
        .expect("should predict from single partial word >= 2 chars");
    assert!(
        partial.starts_with("ila el proyecto"),
        "unexpected partial word prediction: {partial}"
    );
}

#[test]
fn curated_fallback_covers_spanish_and_english_without_double_spaces() {
    // Spanish: 1 word + trailing space
    let es_space = curated_fallback_suggestion("revisa ", true)
        .expect("should suggest Spanish continuation after 1 word + space");
    assert!(!es_space.starts_with(' '), "must not start with space: {es_space:?}");
    assert!(es_space.contains("tests"), "got: {es_space}");

    // Spanish: partial word >= 2 chars with/without accent
    let es_part = curated_fallback_suggestion("ex", true)
        .expect("should suggest Spanish continuation for 2-char partial word");
    assert!(es_part.starts_with("plica "), "got: {es_part}");
    let es_accent = curated_fallback_suggestion("añ", true)
        .expect("should match accented Spanish starter");
    assert!(es_accent.starts_with("ade "), "got: {es_accent}");

    // English: 1 word + trailing space and 2-char partial word
    let en_space = curated_fallback_suggestion("fix ", false)
        .expect("should suggest English continuation after 1 word + space");
    assert!(!en_space.starts_with(' '), "must not start with space: {en_space:?}");
    assert!(en_space.contains("tests"), "got: {en_space}");

    let en_part = curated_fallback_suggestion("im", false)
        .expect("should suggest English continuation for 2-char partial word");
    assert!(en_part.starts_with("plement "), "got: {en_part}");

    // Strict ES/EN isolation: neutral dev loanword in Spanish UI must NOT leak English curated prose,
    // while explicit English draft auto-switches to English.
    assert!(curated_fallback_suggestion("debug ", true).is_none());
    let en_in_es_ui = curated_fallback_suggestion("debug this ", true)
        .expect("explicit English draft should suggest English curated phrase even in Spanish UI");
    assert!(en_in_es_ui.contains("root cause"), "got: {en_in_es_ui}");

    // Slash commands never trigger curated fallback
    assert!(curated_fallback_suggestion("/ex", true).is_none());
}

#[test]
fn synthetic_prompts_and_secrets_never_poison_predictive_memory_and_en_autodetects() {
    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    for bad in [
        "[Corrección en vivo del usuario]\ncambia esto",
        "Continúa exactamente la tarea pendiente desde donde se detuvo al alcanzar el límite.",
        "Recuperación automática tras hang silencioso (1/2). Verifica lo ya escrito.",
        "Analiza las imágenes o archivos adjuntos.",
        "### Cockpit · Bugs (1)",
        concat!("use token ghp_", "1234567890abcdef", "1234567890abcdef"),
    ] {
        usage.record_phrase_at(bad, "/proj/a", now);
    }
    assert!(usage.phrases.is_empty());
    assert!(usage.next_word_bigrams.is_empty());

    // English auto-detection works even when UI prefers Spanish
    assert!(!detect_draft_prefer_spanish("please fix the ", "", true));
    assert!(!detect_draft_prefer_spanish("can you explain ", "", true));
    assert!(detect_draft_prefer_spanish("revisa los cambios", "", false));
    assert!(detect_draft_prefer_spanish("qué pasó con ", "", false));

    // Polite English prefix triggers English curated completion even in Spanish UI
    let en_polite = curated_fallback_suggestion("please fix ", true)
        .expect("should suggest English completion after polite prefix");
    assert!(en_polite.contains("tests"), "got: {en_polite}");

    // General non-dev curated fallback works in both English & Spanish
    let gen_en = curated_general_fallback_suggestion("help me ", true).expect("general EN");
    assert!(gen_en.contains("message"), "got: {gen_en}");
    let gen_es = curated_general_fallback_suggestion("resume ", false).expect("general ES");
    assert!(gen_es.contains("puntos"), "got: {gen_es}");

    // Single-word Markov preserves Spanish accents
    for _ in 0..2 {
        usage.record_phrase_at("revisión completa del módulo", "/proj/a", now);
    }
    let acc = usage.predict_next_phrase("revi", now).expect("accented single word");
    assert!(acc.starts_with("sión"), "expected accented suffix, got: {acc}");
}

#[test]
fn fold_spanish_handles_ene_pii_filter_synthetic_and_punctuation_guards() {
    let now = 1_800_000_000u64;
    assert_eq!(fold_spanish("Añade contraseña"), "anade contrasena");
    assert!(contains_secret_or_pii("mi contraseña nueva es 1234"));
    assert!(is_synthetic_internal_prompt("[Auto-Failover desde AGY] reanuda"));
    assert!(is_synthetic_internal_prompt("(### Cockpit · Bugs (1))"));

    let mut usage = AutocompleteUsage::default();
    for _ in 0..3 {
        usage.record_phrase_at("revisa los errores de compilación", "/proj/a", now);
    }
    // Trailing punctuation must NOT trigger mid-word suffix completion.
    assert!(usage.predict_next_phrase("revisa los err)", now).is_none());
    assert!(suggest_bilingual_continuation("sin (rom)", "", true, false).is_none());

    // Universal session rejection suppresses explicit Esc and repeated typed-past ignores.
    usage.record_dismiss("revisa los ", "errores de compilación");
    assert!(usage.is_suggestion_suppressed("revisa los ", "errores de compilación"));
    assert!(!usage.is_suggestion_suppressed("corre ", "los tests"));
    usage.record_implicit_reject("corre ", "los tests");
    assert!(!usage.is_suggestion_suppressed("corre ", "los tests"));
    usage.record_implicit_reject("corre ", "los tests");
    assert!(usage.is_suggestion_suppressed("corre ", "los tests"));
}

#[test]
fn project_isolation_and_one_off_typo_guard_block_cross_project_and_rant_leaks() {
    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    // One-off rant/typo from another project (`inertia`) must never leak into `agent-orchestrator`.
    usage.record_phrase_at("puedes hacer un inertia vs sculta?", "/work/inertia", now - 60);
    usage.record_phrase_at("no me respondiste maldito", "/work/inertia", now - 60);
    usage.record_phrase_at("fue visa pre pagada agrega lo que falta", "/work/inertia", now - 60);
    usage.record_phrase_at("cockpit ahora estar super otpmizado?", "/work/cockpit", now - 86_400 * 10);

    assert!(usage.phrases.values().all(|e| !e.text.contains("visa")));
    assert!(
        usage
            .best_phrase_match("puedes", 6, "/work/cockpit", now)
            .is_none(),
        "one-off other-project phrase must not leak"
    );
    assert!(
        usage
            .suggest_similar_phrase("no me respondiste", "/work/cockpit", now)
            .is_none(),
        "other-project one-off must not match in similar phrases"
    );
    assert!(
        usage
            .best_phrase_match("cockpit", 7, "/work/cockpit", now)
            .is_none(),
        "stale >7d one-off typo must expire"
    );
    // One-off Markov typo must NOT complete single partial word
    usage.record_phrase_at("teroria extraña aqui", "/work/cockpit", now);
    assert!(
        usage.predict_next_phrase("tero", now).is_none(),
        "single-occurrence typo must not fire single-word Markov"
    );

    // sanitize_loaded cleans synthetic ngram residue and wrong uppercase `"a": "A"`.
    usage.next_word_trigrams.insert(
        "el turno".into(),
        vec![NextWordEntry {
            word: "interrumpido".into(),
            count: 2,
            last_used_secs: now,
            project_dir: String::new(),
        }],
    );
    usage.bigram_display.insert("a".into(), "A".into());
    usage.bigram_display.insert("gpu".into(), "GPU".into());
    usage.sanitize_loaded();
    assert!(!usage.next_word_trigrams.contains_key("el turno"));
    // Redundant `"a" => "a"` (after sanitizing wrong `"a" => "A"`) is pruned to save JSON bytes.
    assert_eq!(usage.bigram_display.get("a"), None);
    assert_eq!(usage.bigram_display.get("gpu").map(String::as_str), Some("GPU"));
}

#[test]
fn bilingual_mid_sentence_continuation_and_word_completion_work_in_es_and_en() {
    // Spanish mid-sentence after trailing space
    let es1 = suggest_bilingual_continuation("necesito que ", "", true, false)
        .expect("ES mid-clause after space");
    assert!(es1.contains("revises"), "got: {es1}");
    let es2 = suggest_bilingual_continuation("hola, arreglalo y ", "", false, false)
        .expect("ES mid-clause auto-detected even in EN UI");
    assert!(es2.contains("súbelo"), "got: {es2}");
    let es3 = suggest_bilingual_continuation("mejora el sistema de pred", "", true, false)
        .expect("ES partial word after trigger");
    assert!(es3.starts_with("icción"), "got: {es3}");

    // English mid-sentence after trailing space and partial word
    let en1 = suggest_bilingual_continuation("ok, make sure ", "", true, false)
        .expect("EN mid-clause auto-detected even in ES UI");
    assert!(en1.contains("tests pass"), "got: {en1}");
    let en2 = suggest_bilingual_continuation("update it without bro", "", true, false);
    assert!(en2.is_none());
    let en3 = suggest_bilingual_continuation("update it without bre", "", true, false)
        .expect("EN partial trigger completion");
    assert!(en3.starts_with("aking "), "got: {en3}");

    // Context-aware word completion harvests live conversation terms & accented vocab
    let ai_reply = "Podemos optimizar la telemetría y la predicción de texto en tiempo real.";
    let w_conv = complete_word_in_context("revisa la tele", ai_reply, true, false)
        .expect("harvests telemetría from conversation");
    assert_eq!(w_conv, "metría");
    let w_es = complete_word_in_context("mejora el rend", "", true, false)
        .expect("curated ES vocabulary");
    assert_eq!(w_es, "imiento");
    let w_en = complete_word_in_context("check the perf", "", true, false)
        .expect("curated EN vocabulary auto-detected");
    assert_eq!(w_en, "ormance");
}

#[test]
fn sentence_splitting_preserves_dotted_filenames_and_versions() {
    let mut usage = AutocompleteUsage::default();
    let now = 1_700_000_000u64;
    usage.record_phrase_at("revisa composer.rs y corre cargo test", "/work/cockpit", now);

    let revisa_next = usage
        .next_word_bigrams
        .get("revisa")
        .expect("bigram entry for 'revisa'");
    assert!(
        revisa_next.iter().any(|e| e.word == "composer.rs"),
        "expected 'composer.rs' after 'revisa', got: {:?}",
        revisa_next
    );
    assert!(
        usage
            .next_word_trigrams
            .get("revisa composer.rs")
            .is_some_and(|list| list.iter().any(|e| e.word == "y")),
        "expected trigram 'revisa composer.rs' -> 'y'"
    );
    assert!(
        !usage.next_word_bigrams.contains_key("rs"),
        "'rs' must not be learned as a standalone sentence-start key"
    );

    let cont = suggest_bilingual_continuation("arregla ota.rs lo antes ", "", true, false);
    assert_eq!(cont.as_deref(), Some("posible"));
}

#[test]
fn long_one_off_phrases_stage_until_repeated_and_never_evict_short_habits() {
    let mut usage = AutocompleteUsage::default();
    let now = 1_800_000_000u64;
    let long_prompt = "necesito que revises todo el historial completo del proyecto y me digas por qué esta parte específica tarda tanto en cargar hoy";
    assert!(long_prompt.chars().count() > MAX_SHORT_ONE_OFF_PHRASE_CHARS);

    // Primer uso: entra en `phrase_staging`, NO ocupa slot en `phrases`.
    usage.record_phrase_at(long_prompt, "/work/cockpit", now);
    assert!(!usage.phrases.contains_key(&fold_spanish(long_prompt)));
    assert!(usage.phrase_staging.contains_key(&fold_spanish(long_prompt)));

    // Segundo uso: se promueve a `phrases` con `count == 2`.
    usage.record_phrase_at(long_prompt, "/work/cockpit", now + 60);
    let promoted = usage
        .phrases
        .get(&fold_spanish(long_prompt))
        .expect("long phrase should promote on 2nd use");
    assert_eq!(promoted.count, 2);

    // Pruning protege frases repetidas y cortas frente a largas `count == 1`.
    let mut map = HashMap::new();
    map.insert(
        "sube los cambios".to_string(),
        PhraseEntry {
            text: "sube los cambios".to_string(),
            count: 2,
            last_used_secs: now - 86_400 * 10,
            project_dir: String::new(),
            dismiss_count: 0,
        },
    );
    map.insert(
        "corre los tests".to_string(),
        PhraseEntry {
            text: "corre los tests".to_string(),
            count: 1,
            last_used_secs: now - 3600,
            project_dir: String::new(),
            dismiss_count: 0,
        },
    );
    let long_text = "x".repeat(145);
    map.insert(
        long_text.clone(),
        PhraseEntry {
            text: long_text.clone(),
            count: 1,
            last_used_secs: now,
            project_dir: String::new(),
            dismiss_count: 0,
        },
    );
    prune_phrase_map(&mut map, 2, now);
    assert!(map.contains_key("sube los cambios"));
    assert!(map.contains_key("corre los tests"));
    assert!(!map.contains_key(&long_text));
}

#[test]
fn spanish_grammar_guides_word_completion_and_diacritic_ngrams() {
    // Concordancia género/número/infinitivo en `complete_word_in_context`
    assert_eq!(
        complete_word_in_context("el actuali", "", true, false).as_deref(),
        Some("zador")
    );
    assert_eq!(
        complete_word_in_context("la actuali", "", true, false).as_deref(),
        Some("zación")
    );
    assert_eq!(
        complete_word_in_context("las actuali", "", true, false).as_deref(),
        Some("zaciones")
    );
    assert_eq!(
        complete_word_in_context("los archiv", "", true, false).as_deref(),
        Some("os")
    );
    assert_eq!(
        complete_word_in_context("para actuali", "", true, false).as_deref(),
        Some("zar")
    );

    // Separación de diacríticos contrastivos (`está` verbo vs `esta` demostrativo)
    let mut usage = AutocompleteUsage::default();
    let now = 1_800_000_000u64;
    for i in 0..3 {
        usage.record_phrase_at("ahora está mejor el panel", "/work/cockpit", now + i);
        usage.record_phrase_at("revisa esta pantalla principal", "/work/cockpit", now + i);
    }
    let after_verb = usage.predict_next_phrase("ahora está ", now + 10);
    let after_det = usage.predict_next_phrase("revisa esta ", now + 10);
    assert!(
        after_verb.as_deref().is_some_and(|s| s.starts_with("mejor")),
        "expected 'mejor' after 'está ', got: {after_verb:?}"
    );
    assert!(
        after_det.as_deref().is_some_and(|s| s.starts_with("pantalla")),
        "expected 'pantalla' after 'esta ', got: {after_det:?}"
    );
}

#[test]
fn sanitize_filters_typos_synthetic_interrupts_and_backfills_templates() {
    let mut usage = AutocompleteUsage::default();
    let now = now_unix_secs();
    // Prompt sintético de corte no debe guardarse
    usage.record_phrase_at(
        "Corte/interrupción previa. Retoma exacto desde donde quedó",
        "/work/cockpit",
        now,
    );
    assert!(usage.phrases.is_empty());

    // Typos no deben entrar a bigramas
    usage.record_phrase_at("como mejorarrlo y sifue hazta terminar", "/work/cockpit", now);
    assert!(
        usage
            .next_word_bigrams
            .get("como")
            .is_none_or(|v| !v.iter().any(|e| e.word == "mejorarrlo"))
    );

    // Backfill de templates al sanitizar datos heredados
    usage.phrases.insert(
        "arregla ota.rs y corre cargo test".to_string(),
        PhraseEntry {
            text: "arregla ota.rs y corre cargo test".to_string(),
            count: 3,
            last_used_secs: now,
            project_dir: "/work/cockpit".to_string(),
            dismiss_count: 0,
        },
    );
    usage.templates.clear();
    usage.sanitize_loaded();
    assert!(
        !usage.templates.is_empty(),
        "expected sanitize_loaded to backfill templates from existing phrases"
    );
}

#[test]
fn english_grammar_guides_word_completion_and_blocks_bad_ngrams() {
    assert_eq!(
        complete_word_in_context("an err", "", false, false).as_deref(),
        Some("or")
    );
    assert_eq!(
        complete_word_in_context("these err", "", false, false).as_deref(),
        Some("ors")
    );
    assert_eq!(
        complete_word_in_context("without bre", "", false, false).as_deref(),
        Some("aking")
    );
    assert_eq!(
        complete_word_in_context("can opti", "", false, false).as_deref(),
        Some("mize")
    );
    assert_eq!(
        complete_word_in_context("before pus", "", false, false).as_deref(),
        Some("hing")
    );

    let mut usage = AutocompleteUsage::default();
    let now = 1_800_000_000u64;
    for i in 0..3 {
        usage.record_phrase_at("fix this file and check performace", "/work/cockpit", now + i);
        usage.record_phrase_at("review these files before pushing", "/work/cockpit", now + i);
    }
    assert!(
        usage
            .next_word_bigrams
            .get("check")
            .is_none_or(|v| !v.iter().any(|e| e.word == "performace"))
    );
    assert_eq!(
        usage.predict_next_phrase("review these ", now + 10).as_deref(),
        Some("files before pushing")
    );
}

#[test]
fn known_entity_mining_persisted_rejects_telemetry_and_project_markov() {
    let mut usage = AutocompleteUsage::default();
    let now = 1_800_000_000u64;

    // 1. Known-entity slot mining without explicit `@repo:` prefix
    let repos = vec!["orchestrator-runtime".to_string()];
    let skills = vec!["caveman".to_string()];
    let bridges = vec!["roblox-studio".to_string()];
    let branches = vec!["feat/predictive".to_string()];
    for i in 0..2 {
        usage.record_phrase_at_with_known(
            "revisa orchestrator-runtime usando caveman",
            "/proj/cockpit",
            now + i,
            &repos,
            &skills,
            &bridges,
            &branches,
        );
    }
    assert!(
        usage
            .templates
            .values()
            .any(|t| t.text.contains("{REPO}") && t.text.contains("{SKILL}")),
        "expected template with {{REPO}} and {{SKILL}}, got {:?}",
        usage.templates.values().map(|t| &t.text).collect::<Vec<_>>()
    );

    // 2. Persisted Esc rejection survives JSON roundtrip; record_accept clears it & logs KSR
    usage.record_dismiss_at("revisa ", "los cambios", now);
    assert!(usage.is_suggestion_suppressed("revisa ", "los cambios"));
    assert_eq!(usage.telemetry.dismiss_esc, 1);

    let json = serde_json::to_string(&usage).unwrap();
    let mut reloaded: AutocompleteUsage = serde_json::from_str(&json).unwrap();
    assert!(
        reloaded.is_suggestion_suppressed("revisa ", "los cambios"),
        "persisted rejection must survive restart"
    );
    reloaded.record_accept("revisa ", "los cambios", false);
    assert!(!reloaded.is_suggestion_suppressed("revisa ", "los cambios"));
    assert_eq!(reloaded.telemetry.accept_full, 1);
    assert_eq!(reloaded.telemetry.chars_saved, "los cambios".chars().count() as u64);

    // 3. Project-aware Markov prefers same-project continuation over another project
    for i in 0..3 {
        reloaded.record_phrase_at("compila el binario principal ahora", "/proj/rust", now + i);
        reloaded.record_phrase_at("compila el mapa roblox ahora", "/proj/roblox", now + i);
    }
    assert_eq!(
        reloaded
            .predict_next_phrase_in_project("compila el ", "/proj/rust", now + 20)
            .as_deref(),
        Some("binario principal ahora")
    );
    assert_eq!(
        reloaded
            .predict_next_phrase_in_project("compila el ", "/proj/roblox", now + 20)
            .as_deref(),
        Some("mapa roblox ahora")
    );

    // 4. Single-word Markov chain preserves contrastive Spanish diacritics (`está` vs `esta`)
    let mut es_usage = AutocompleteUsage::default();
    for i in 0..3 {
        es_usage.record_phrase_at("todavía está listo ahora", "/proj/es", now + i);
        es_usage.record_phrase_at("revisa esta pantalla principal", "/proj/es", now + i);
    }
    assert_eq!(
        es_usage
            .predict_next_phrase_in_project("todav", "/proj/es", now + 10)
            .as_deref(),
        Some("ía está listo ahora")
    );

    // 5. Markov lemma backoff (`corre los tests` x3 -> `está corriendo ` inherits `los tests`)
    let mut lemma_usage = AutocompleteUsage::default();
    for i in 0..3 {
        lemma_usage.record_phrase_at("corre los tests ahora", "/proj/es", now + i);
    }
    assert_eq!(
        lemma_usage
            .predict_next_phrase_in_project("está corriendo ", "/proj/es", now + 10)
            .as_deref(),
        Some("los tests ahora")
    );
}
