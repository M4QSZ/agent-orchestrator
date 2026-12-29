use super::*;

#[test]
fn autocorrects_common_spanish_and_english_typos_on_space() {
    let ignored = HashSet::new();
    let cases = [
        ("estos buts ", true, "buts", "bugs"),
        ("estos bugs qeu ", true, "qeu", "que"),
        ("sigue hazta ", true, "hazta", "hasta"),
        ("creo que le falta diccionaro ", true, "diccionaro", "diccionario"),
        ("el texto predcitivo ", true, "predcitivo", "predictivo"),
        ("sifue ", true, "sifue", "sigue"),
        ("necesto ", true, "necesto", "necesito"),
        ("errror ", true, "errror", "error"),
        ("Qeu ", true, "Qeu", "Que"),
        ("fix teh ", false, "teh", "the"),
        ("we recieve ", false, "recieve", "receive"),
        ("the functon ", false, "functon", "function"),
    ];
    for (text, prefer_es, orig, expected) in cases {
        let m = autocorrect_committed_word(text, text.len(), prefer_es, &[], &ignored)
            .unwrap_or_else(|| panic!("expected autocorrect for `{text}` -> `{expected}`"));
        assert_eq!(m.original, orig, "for `{text}`");
        assert_eq!(m.replacement, expected, "for `{text}`");
    }
}

#[test]
fn never_autocorrects_code_paths_mentions_acronyms_or_ignored_words() {
    let mut ignored = HashSet::new();
    ignored.insert("hazta".to_string());
    let safe_cases = [
        ("revisa `qeu` ", true),
        ("mira @buts ", true),
        ("ejecuta /hazta ", true),
        ("en src/qeu ", true),
        ("usa API ", true),
        ("llama useState ", true),
        ("sigue hazta ", true), // ignored by user revert
        ("hola mundo ", true),
        ("arregla los bugs ", true),
    ];
    for (text, prefer_es) in safe_cases {
        let m = autocorrect_committed_word(text, text.len(), prefer_es, &[], &ignored);
        assert!(m.is_none(), "should not autocorrect `{text}`, got {m:?}");
    }
}

#[test]
fn suggests_word_corrections_while_typing_before_space() {
    let ignored = HashSet::new();
    let chips = suggest_word_corrections("estos buts", 10, true, &[], &ignored, 3);
    assert!(
        chips.iter().any(|c| c.replacement == "bugs" && c.replace_start == 6 && c.replace_end == 10),
        "expected `bugs` chip, got {chips:?}"
    );
    let qeu_chips = suggest_word_corrections("qeu", 3, true, &[], &ignored, 3);
    assert_eq!(qeu_chips.first().map(|c| c.replacement.as_str()), Some("que"));
}

#[test]
fn strict_es_en_isolation_and_distance2_symspell_autocorrect() {
    let ignored = HashSet::new();
    // In Spanish mode, English-only exact typos like `teh` or `wroking` must NOT autocorrect to English prose.
    let teh_es = autocorrect_committed_word("mira teh ", 9, true, &[], &ignored);
    assert!(
        teh_es.as_ref().is_none_or(|m| m.replacement != "the"),
        "Spanish mode must never autocorrect to English `the`: {teh_es:?}"
    );
    let wroking_es = autocorrect_committed_word("esto wroking ", 13, true, &[], &ignored);
    assert!(
        wroking_es.as_ref().is_none_or(|m| m.replacement != "working"),
        "Spanish mode must never autocorrect to English `working`: {wroking_es:?}"
    );

    // SymSpell distance-2 auto-correction on long unambiguous Spanish & English typos.
    let dist2_es = autocorrect_committed_word("revisa la confguracon ", 22, true, &[], &ignored)
        .expect("expected distance-2 Spanish correction for confguracon");
    assert_eq!(dist2_es.replacement, "configuración");

    let dist2_en = autocorrect_committed_word("improve perfroance ", 19, false, &[], &ignored)
        .expect("expected distance-2 English correction for perfroance");
    assert_eq!(dist2_en.replacement, "performance");
}
