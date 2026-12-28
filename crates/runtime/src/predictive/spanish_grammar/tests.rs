use super::*;

#[test]
fn preserves_contrastive_spanish_diacritics_and_enie() {
    assert_eq!(ngram_key_spanish("está"), "está");
    assert_eq!(ngram_key_spanish("esta"), "esta");
    assert_ne!(ngram_key_spanish("está"), ngram_key_spanish("esta"));
    assert_eq!(ngram_key_spanish("año"), "año");
    assert_eq!(ngram_key_spanish("diseño"), "diseño");
    assert_eq!(ngram_key_spanish("actualización"), "actualizacion");
}

#[test]
fn enforces_spanish_gender_number_and_mood_agreement() {
    // Género y número
    assert!(spanish_grammar_score(None, "el", "archivo") > 0);
    assert!(spanish_grammar_score(None, "el", "actualización") <= -100);
    assert!(spanish_grammar_score(None, "la", "actualización") > 0);
    assert!(spanish_grammar_score(None, "la", "archivo") <= -100);
    assert!(spanish_grammar_score(None, "las", "actualizaciones") > 0);
    assert!(spanish_grammar_score(None, "las", "archivo") <= -100);
    assert!(spanish_grammar_score(None, "el", "sistema") > 0);
    assert!(spanish_grammar_score(None, "el", "área") > 0);
    assert!(spanish_grammar_score(None, "las", "áreas") > 0);
    // Spanglish técnico
    assert!(spanish_grammar_score(None, "el", "commit") > 0);
    assert!(spanish_grammar_score(None, "la", "UI") > 0);
    // Infinitivo y subjuntivo
    assert!(spanish_grammar_score(None, "para", "actualizar") > 0);
    assert!(spanish_grammar_score(Some("para"), "que", "funcione") > 0);
    assert!(spanish_grammar_score(Some("para"), "que", "funcionar") <= -100);
    // Contracciones y eufonía
    assert!(spanish_grammar_score(None, "a", "el") <= -100);
    assert!(spanish_grammar_score(None, "de", "el") <= -100);
    assert!(spanish_grammar_score(None, "y", "instalar") <= -100);
    assert!(spanish_grammar_score(None, "o", "optimizar") <= -100);
    assert!(spanish_grammar_score(None, "de", "de") <= -100);
    // `está` (verbo) no aplica restricción de género femenino de `esta`
    assert_eq!(spanish_grammar_score(None, "está", "mejor"), 0);
}

#[test]
fn detects_common_spanish_typos_without_false_positives() {
    assert!(is_likely_typo("mejorarrlo", 1));
    assert!(is_likely_typo("sifue", 1));
    assert!(is_likely_typo("hazta", 2));
    assert!(is_likely_typo("necesto", 1));
    assert!(is_likely_typo("errror", 1));
    assert!(!is_likely_typo("mejorarlo", 1));
    assert!(!is_likely_typo("sigue", 1));
    assert!(!is_likely_typo("hasta", 1));
    assert!(!is_likely_typo("cambios", 1));
    assert!(!is_likely_typo("actualizaciones", 1));
    // Palabras usadas >= 4 veces se respetan como vocabulario personal/jerga
    assert!(!is_likely_typo("hazta", 4));
}

#[test]
fn truncates_long_ghost_text_at_clause_boundary_without_dangling_words() {
    let long = " el rendimiento y la precisión del motor predictivo, pero además revisa todos los archivos de la carpeta";
    let cut = truncate_ghost_to_clause(long, 58);
    assert!(cut.chars().count() <= 58, "got: {cut:?}");
    assert!(!cut.ends_with(" de"), "dangling prep: {cut:?}");
    assert!(!cut.ends_with(" del"), "dangling prep: {cut:?}");
}

#[test]
fn enforces_english_articles_plural_modals_gerunds_and_typos() {
    // Phonetic `a` vs `an`
    assert!(english_grammar_score(None, "an", "error") > 0);
    assert!(english_grammar_score(None, "an", "hour") > 0);
    assert!(english_grammar_score(None, "an", "api") > 0);
    assert!(english_grammar_score(None, "an", "llm") > 0);
    assert!(english_grammar_score(None, "an", "file") <= -100);
    assert!(english_grammar_score(None, "an", "user") <= -100);
    assert!(english_grammar_score(None, "an", "url") <= -100);
    assert!(english_grammar_score(None, "a", "user") > 0);
    assert!(english_grammar_score(None, "a", "url") > 0);
    assert!(english_grammar_score(None, "a", "error") <= -100);
    // Spanish `voy a actualizar` must NOT be rejected by English `a` rule
    assert!(spanish_grammar_score(Some("voy"), "a", "actualizar") > 0);

    // Singular / plural determiners
    assert!(english_grammar_score(None, "this", "file") > 0);
    assert!(english_grammar_score(None, "this", "files") <= -100);
    assert!(english_grammar_score(None, "these", "files") > 0);
    assert!(english_grammar_score(None, "these", "file") <= -100);

    // Modals + base verb vs invalid `-ing` / 3rd person `-s`
    assert!(english_grammar_score(None, "can", "optimize") > 0);
    assert!(english_grammar_score(None, "can", "optimizing") <= -100);
    assert!(english_grammar_score(None, "doesn't", "works") <= -100);

    // Gerund after prepositions
    assert!(english_grammar_score(None, "without", "breaking") > 0);
    assert!(english_grammar_score(None, "before", "pushing") > 0);

    // Subject-verb agreement
    assert!(english_grammar_score(None, "they", "is") <= -100);
    assert!(english_grammar_score(None, "it", "are") <= -100);

    // English typos
    assert!(is_likely_typo("performace", 1));
    assert!(is_likely_typo("improvment", 1));
    assert!(is_likely_typo("erorr", 1));
    assert!(!is_likely_typo("performance", 1));
    assert!(!is_likely_typo("improvements", 1));
}

#[test]
fn enforces_spanish_and_english_verb_conjugation_rules() {
    // ES gerundios y bloqueo de infinitivo/indicativo tras progresivos
    assert!(spanish_grammar_score(None, "está", "corriendo") > 0);
    assert!(spanish_grammar_score(None, "sigue", "fallando") > 0);
    assert!(spanish_grammar_score(None, "estaba", "compilando") > 0);
    assert!(spanish_grammar_score(None, "están", "construyendo") > 0);
    assert!(spanish_grammar_score(None, "está", "corre") <= -100);
    assert!(spanish_grammar_score(None, "sigue", "fallar") <= -100);
    // Participio adjetival tras está/están/estaba NO se bloquea
    assert!(spanish_grammar_score(None, "está", "roto") >= 0);
    assert!(spanish_grammar_score(None, "está", "hecho") >= 0);
    assert!(spanish_grammar_score(None, "están", "guardados") >= 0);
    // `esta` (sin tilde) sigue pidiendo femenino singular, no gerundio
    assert!(spanish_grammar_score(None, "esta", "pantalla") > 0);
    // Sustantivos en -ado NO se rompen tras determinante
    assert!(spanish_grammar_score(None, "el", "estado") > 0);
    assert!(spanish_grammar_score(None, "un", "resultado") > 0);
    // Tiempos compuestos ES
    assert!(spanish_grammar_score(None, "ha", "roto") > 0);
    assert!(spanish_grammar_score(None, "he", "hecho") > 0);
    assert!(spanish_grammar_score(None, "hemos", "resuelto") > 0);
    assert!(spanish_grammar_score(None, "ha", "correr") <= -100);
    assert!(spanish_grammar_score(None, "he", "corriendo") <= -100);
    assert_eq!(spanish_grammar_score(None, "ha", "de"), 0);

    // EN progresivo, voz pasiva y perfectivo
    assert!(english_grammar_score(None, "is", "running") > 0);
    assert!(english_grammar_score(None, "are", "building") > 0);
    assert!(english_grammar_score(None, "is", "using") > 0);
    assert!(english_grammar_score(None, "is", "run") <= -100);
    assert!(english_grammar_score(None, "is", "runs") <= -100);
    assert!(english_grammar_score(None, "is", "broken") >= 0);
    assert!(english_grammar_score(None, "was", "fixed") >= 0);
    assert!(english_grammar_score(None, "are", "built") >= 0);
    assert!(english_grammar_score(None, "is", "ready") >= 0);
    assert!(english_grammar_score(None, "is", "open") >= 0);
    assert!(english_grammar_score(None, "has", "broken") > 0);
    assert!(english_grammar_score(None, "have", "written") > 0);
    assert!(english_grammar_score(None, "has", "break") <= -100);
    assert!(english_grammar_score(None, "have", "to") > 0);
    // 3ª persona singular EN
    assert!(english_grammar_score(None, "it", "compiles") > 0);
    assert!(english_grammar_score(None, "it", "compile") < 0);
    assert!(english_grammar_score(Some("can"), "it", "compile") >= 0);
    assert!(english_grammar_score(Some("can"), "it", "compiles") <= -100);
    assert!(english_grammar_score(None, "can", "doing") <= -100);
    assert!(english_grammar_score(None, "is", "crash") <= -100);
    assert!(english_grammar_score(Some("it"), "still", "fails") > 0);
    assert!(english_grammar_score(Some("have"), "to", "compile") > 0);
    assert!(english_grammar_score(Some("have"), "to", "compiles") <= -100);
    assert!(bilingual_grammar_score(None, "has", "tests") >= 0);
    assert!(bilingual_grammar_score(None, "has", "better") >= 0);
    assert!(spanish_grammar_score(None, "está", "añade") <= -100);
    assert!(spanish_grammar_score(None, "está", "diseña") <= -100);
    assert!(spanish_grammar_score(None, "esta", "fallando") <= -100);
    assert!(spanish_grammar_score(None, "la", "corriendo") <= -100);
    assert!(spanish_grammar_score(None, "esté", "corre") <= -100);
    assert!(spanish_grammar_score(None, "ha", "dado") > 0);
    assert!(english_grammar_score(None, "this", "file") > 0);
}

#[test]
fn enforces_spanish_tense_mood_person_and_passive_coherence() {
    // Cláusula condicional `si` rechaza condicional y futuro, pero `no sé si` (interrogativa indirecta) lo permite.
    assert!(spanish_grammar_score(None, "si", "funcionaría") <= -100);
    assert!(spanish_grammar_score(None, "si", "funcionará") <= -100);
    assert!(spanish_grammar_score(None, "si", "funcionara") > 0);
    assert!(spanish_grammar_score(None, "si", "hubiera") > 0);
    assert!(spanish_grammar_score(Some("sé"), "si", "funcionará") >= 0);
    assert!(spanish_grammar_score(Some("ver"), "si", "mejorará") >= 0);

    // Subjuntivo imperfecto obligado tras `como si` / `gustaría que` / `quería que`.
    assert!(spanish_grammar_score(Some("como"), "si", "fuera") > 0);
    assert!(spanish_grammar_score(Some("gustaría"), "que", "funcionara") > 0);
    assert!(spanish_grammar_score(Some("gustaría"), "que", "funcionar") <= -100);
    assert!(spanish_grammar_score(Some("quería"), "que", "funcionará") <= -100);

    // Coherencia temporal con adverbios (`ayer` vs `mañana`).
    assert!(spanish_grammar_score(None, "ayer", "funcionó") > 0);
    assert!(spanish_grammar_score(None, "ayer", "funcionará") <= -100);
    assert!(spanish_grammar_score(None, "mañana", "funcionará") > 0);
    assert!(spanish_grammar_score(None, "mañana", "funcionó") <= -100);

    // Concordancia estricta de persona sujeto-verbo.
    assert!(spanish_grammar_score(None, "yo", "tengo") > 0);
    assert!(spanish_grammar_score(None, "yo", "tienen") <= -100);
    assert!(spanish_grammar_score(None, "nosotros", "tenemos") > 0);
    assert!(spanish_grammar_score(None, "nosotros", "tengo") <= -100);
    assert!(spanish_grammar_score(None, "ellos", "funcionan") > 0);
    assert!(spanish_grammar_score(None, "ellos", "estoy") <= -100);

    // Perífrasis y tiempos compuestos ampliados + voz pasiva.
    assert!(spanish_grammar_score(None, "hubiera", "resuelto") > 0);
    assert!(spanish_grammar_score(None, "habría", "hecho") > 0);
    assert!(spanish_grammar_score(None, "podría", "mejorar") > 0);
    assert!(spanish_grammar_score(Some("acabo"), "de", "probar") > 0);
    assert!(spanish_grammar_score(None, "fue", "corregido") > 0);
    assert!(spanish_grammar_score(None, "fue", "corregir") <= -100);
}
