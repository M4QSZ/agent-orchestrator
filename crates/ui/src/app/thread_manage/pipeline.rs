// cockpit-size: Las etapas de la canalización comparten el hilo activo y deben respetar el orden de ejecución de los pasos.
use super::*;

pub(super) struct GhostPredictionInput<'a> {
    pub(super) current_line: &'a str,
    pub(super) trimmed: &'a str,
    pub(super) usage: &'a orchestrator_runtime::autocomplete_usage::AutocompleteUsage,
    pub(super) active_project_dir: &'a str,
    pub(super) now_secs: u64,
    pub(super) thread_user_phrases: &'a [String],
    pub(super) workspace_files: &'a [String],
    pub(super) contextual: &'a ContextualAutocompleteInput<'a>,
    pub(super) turn_index: Option<&'a orchestrator_runtime::predictive::TurnPredictionIndex>,
    pub(super) entity_index: Option<&'a orchestrator_runtime::predictive::WorkspaceEntityIndex>,
}

pub(super) fn is_file_action_cue_word(folded_word: &str) -> bool {
    matches!(
        folded_word,
        "revisa"
            | "revisar"
            | "edita"
            | "editar"
            | "abre"
            | "abrir"
            | "lee"
            | "leer"
            | "modifica"
            | "modificar"
            | "mira"
            | "checa"
            | "busca"
            | "buscar"
            | "inspecciona"
            | "analiza"
            | "compara"
            | "actualiza"
            | "actualizar"
            | "corrige"
            | "corregir"
            | "arregla"
            | "arreglar"
            | "mejora"
            | "mejorar"
            | "optimiza"
            | "refactoriza"
            | "depura"
            | "borra"
            | "elimina"
            | "crea"
            | "mueve"
            | "renombra"
            | "cambia"
            | "explica"
            | "resume"
            | "toca"
            | "archivo"
            | "archivos"
            | "fichero"
            | "ficheros"
            | "ruta"
            | "modulo"
            | "script"
            | "clase"
            | "vista"
            | "panel"
            | "componente"
            | "check"
            | "edit"
            | "open"
            | "read"
            | "look"
            | "inspect"
            | "analyze"
            | "search"
            | "find"
            | "modify"
            | "fix"
            | "update"
            | "review"
            | "improve"
            | "optimize"
            | "refactor"
            | "debug"
            | "delete"
            | "remove"
            | "create"
            | "move"
            | "rename"
            | "explain"
            | "summarize"
            | "touch"
            | "file"
            | "files"
            | "path"
            | "module"
            | "component"
            | "view"
    )
}

pub(super) fn is_file_connector_word(folded_word: &str) -> bool {
    matches!(
        folded_word,
        "el" | "la"
            | "los"
            | "las"
            | "un"
            | "una"
            | "en"
            | "de"
            | "del"
            | "a"
            | "al"
            | "con"
            | "the"
            | "an"
            | "in"
            | "on"
            | "of"
            | "at"
            | "to"
            | "from"
            | "for"
            | "into"
            | "with"
    )
}

pub(super) fn has_code_or_file_intent(trimmed: &str) -> bool {
    let draft_folded = orchestrator_runtime::autocomplete_usage::fold_spanish(trimmed);
    [
        "bug", "error", "fallo", "cambio", "diff", "codigo", "code", "archivo", "file", "fichero",
        "ruta", "path", "revis", "arregl", "corrig", "edit", "fix", "test", "prueba", "mejor",
        "optimiz", "refactor", "func", "modulo", "module", "problema", "issue", "abre", "open",
        "lee", "read", "busca", "find", "compil", "build", "debug", "depur", "panel", "vista",
    ]
    .iter()
    .any(|kw| draft_folded.contains(kw))
}

fn match_path_segment_suffix(rel: &str, last_word: &str) -> Option<String> {
    if !last_word.contains('/') {
        return None;
    }
    let q_low = last_word.to_ascii_lowercase();
    let rel_low = rel.to_ascii_lowercase();
    for (idx, _) in rel_low.match_indices('/') {
        if rel_low[idx + 1..].starts_with(&q_low) {
            let tail_start = idx + 1 + last_word.len();
            if let Some(sfx) = rel.get(tail_start..)
                && !sfx.is_empty()
            {
                return Some(sfx.to_string());
            }
        }
    }
    None
}

/// Pipeline predictivo de ghost-text (`<1ms`, `$0`) en orden estricto de prioridad:
/// a) Prefijo exacto/sin tildes desde `AutocompleteUsage` + historial del hilo actual
/// b) Completado de palabra parcial + archivos del workspace/turno (incl. cue words `"revisa "`/`"edita "`/`"en "` + >=2 chars)
/// c) Continuación por similitud / ancla de últimas 2–3 palabras (frases recordadas + turnos del hilo)
/// d) Predictor Markov personal (trigramas -> bigramas `predict_next_phrase`)
/// e) Siguiente acción contextual derivada de la última respuesta del asistente
#[cfg(test)]
pub(super) fn predict_ghost_suggestion_pipeline(input: &GhostPredictionInput<'_>) -> Option<String> {
    predict_ghost_suggestion_with_tier(input, false).0
}

/// Sugiere el archivo recién modificado/diff/analizado al terminar en una preposición/verbo de archivo
/// seguido de espacio (ej. `"arregla el bug en "` -> `"ota.rs"`).
fn suggest_trailing_context_file(input: &GhostPredictionInput<'_>) -> Option<String> {
    if !input.current_line.ends_with(char::is_whitespace) || input.trimmed.starts_with('/') {
        return None;
    }
    let last_word = input.trimmed.split_whitespace().last()?;
    let folded_last = orchestrator_runtime::autocomplete_usage::fold_spanish(last_word);
    let is_file_prep = is_file_action_cue_word(&folded_last)
        || matches!(folded_last.as_str(), "en" | "in" | "de" | "del" | "of" | "for" | "on" | "into");
    if !is_file_prep {
        return None;
    }
    let draft_low = input.trimmed.to_ascii_lowercase();
    let first_file = input
        .contextual
        .modified_files
        .iter()
        .chain(
            input
                .turn_index
                .into_iter()
                .flat_map(|t| t.recent_files.iter()),
        )
        .chain(input.contextual.analyzed_files.iter())
        .find_map(|path| {
            let fname = path.rsplit('/').next().unwrap_or(path);
            if fname.len() >= 3 && !draft_low.contains(&fname.to_ascii_lowercase()) {
                Some(fname)
            } else {
                None
            }
        })?;
    // Only inject after generic prepositions ("en", "in", "de", "of", "for", "on", "into") when the draft
    // mentions an edit/review/bug/code intent so normal prose isn't hijacked by filenames.
    let generic_prep = matches!(
        folded_last.as_str(),
        "en" | "in" | "de" | "del" | "of" | "for" | "on" | "into"
    );
    if generic_prep {
        let draft_folded = orchestrator_runtime::autocomplete_usage::fold_spanish(input.trimmed);
        let has_code_intent = [
            "bug", "error", "fallo", "cambio", "diff", "codigo", "code", "archivo", "file",
            "revis", "arregl", "corrig", "edit", "fix", "test", "prueba", "mejor", "optimiz",
            "refactor", "func", "modulo", "module", "problema", "issue",
        ]
        .iter()
        .any(|kw| draft_folded.contains(kw));
        if !has_code_intent {
            return None;
        }
    }
    Some(first_file.to_string())
}

/// Sugiere el símbolo vivo más relevante del turno (`render_composer_card`, `BilingualLm`, etc.)
/// tras un sustantivo de símbolo + espacio (`"revisa la función "`, `"en el método "`).
fn suggest_trailing_context_symbol(input: &GhostPredictionInput<'_>) -> Option<String> {
    if !input.current_line.ends_with(char::is_whitespace) || input.trimmed.starts_with('/') {
        return None;
    }
    let last_word = input.trimmed.split_whitespace().last()?;
    let folded_last = orchestrator_runtime::autocomplete_usage::fold_spanish(last_word);
    if !matches!(
        folded_last.as_str(),
        "funcion" | "metodo" | "struct" | "clase" | "simbolo" | "trait" | "enum" | "function"
            | "method" | "class" | "symbol"
    ) {
        return None;
    }
    let draft_low = input.trimmed.to_ascii_lowercase();
    let tidx = input.turn_index?;
    tidx.candidate_symbols(8).into_iter().find_map(|sym| {
        (!draft_low.contains(&sym.to_ascii_lowercase())).then(|| sym.to_string())
    })
}

pub(super) fn predict_ghost_suggestion_with_tier(
    input: &GhostPredictionInput<'_>,
    is_non_dev_chat: bool,
) -> (Option<String>, bool) {
    let (sfx, tier) = predict_ghost_suggestion_detailed(input, is_non_dev_chat);
    (
        sfx,
        tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated),
    )
}

pub(super) fn predict_ghost_suggestion_detailed(
    input: &GhostPredictionInput<'_>,
    is_non_dev_chat: bool,
) -> (Option<String>, Option<orchestrator_runtime::predictive::SuggestionTier>) {
    use orchestrator_runtime::predictive::SuggestionTier;

    let trimmed = input.trimmed;
    let trimmed_chars = trimmed.chars().count();
    if trimmed_chars < 2 {
        return (None, None);
    }
    let is_slash = trimmed.starts_with('/');
    let has_space = trimmed.chars().any(char::is_whitespace);
    let ends_with_space = input.current_line.ends_with(char::is_whitespace);
    let last_word = input
        .current_line
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or("");
    let last_word_chars = last_word.chars().count();

    // Unified scored candidate pool: `(score, suffix, tier)`.
    // Allows suppressed #1 candidates to fall back cleanly to the next-best candidate.
    let mut candidates: Vec<(i32, String, SuggestionTier)> = Vec::new();

    // (1) Prefijo exacto/sin tildes desde hábitos repetidos (`count >= 2`) + historial del hilo actual
    //     (y cláusula final repetida a mitad de oración tras `,` / `;` / `.`).
    if !is_slash && trimmed_chars >= 2 {
        let folded_query = orchestrator_runtime::autocomplete_usage::fold_spanish(trimmed);
        if let Some((raw_sc, suffix)) = input.usage.best_phrase_match_min_count(
            &folded_query,
            trimmed_chars,
            input.active_project_dir,
            input.now_secs,
            2,
        ) {
            candidates.push((520 + raw_sc.clamp(0, 180), suffix, SuggestionTier::PhrasePrefix));
        }
        if let Some((raw_sc, suffix)) = input.usage.best_trailing_clause_match(
            input.current_line,
            input.active_project_dir,
            input.now_secs,
            2,
        ) {
            candidates.push((505 + raw_sc.clamp(0, 170), suffix, SuggestionTier::PhrasePrefix));
        }
        for (ix, phrase) in input.thread_user_phrases.iter().enumerate() {
            let p_chars = phrase.chars().count();
            if p_chars <= trimmed_chars + 2 {
                continue;
            }
            let folded_p = orchestrator_runtime::autocomplete_usage::fold_spanish(phrase);
            if !folded_p.starts_with(&folded_query) {
                continue;
            }
            let suffix: String = phrase.chars().skip(trimmed_chars).collect();
            if !suffix.is_empty() {
                let score = 560 - (ix as i32 * 8).min(80);
                candidates.push((score, suffix, SuggestionTier::ThreadPhrase));
            }
        }
        // (1b) Plantillas con slots (`{FILE}`, `{CMD}`, `{SYM}`, `{ERR}`, `{REPO}`, `{SKILL}`, ...)
        if let Some(tidx) = input.turn_index
            && let Some((raw_sc, suffix)) = orchestrator_runtime::predictive::match_template_for_draft(
                &input.usage.templates,
                trimmed,
                tidx,
                input.active_project_dir,
                input.now_secs,
            )
        {
            candidates.push((500 + raw_sc.clamp(0, 180), suffix, SuggestionTier::Template));
        }
    }

    // (2) Entity-aware inline completion (repos, projects, skills, branches, bridges, models, presets,
    //     threads, peers, symbols, dirs).
    if !is_slash
        && let Some(eidx) = input.entity_index
        && let Some((raw_sc, suffix)) =
            eidx.suggest_inline_entity(input.current_line, trimmed, last_word, ends_with_space)
    {
        let mapped = if raw_sc >= 265 {
            465 + (raw_sc - 260).clamp(0, 140)
        } else {
            375 + (raw_sc - 220).clamp(0, 110)
        };
        candidates.push((mapped, suffix, SuggestionTier::Entity));
    }

    // (3a) Inyección contextual de archivo/símbolo vivo modificado/diff/analizado tras cue + espacio.
    if !is_slash && !is_non_dev_chat {
        if let Some(sym_sfx) = suggest_trailing_context_symbol(input) {
            candidates.push((470, sym_sfx, SuggestionTier::FileCue));
        }
        if let Some(file_sfx) = suggest_trailing_context_file(input) {
            candidates.push((460, file_sfx, SuggestionTier::FileCue));
        }
    }

    // (3b) Completado de palabra parcial + archivos contextuales del turno / diff / backticks / workspace.
    if !last_word.is_empty() && !last_word.starts_with('/') && !last_word.starts_with('@') {
        let has_prev_words = trimmed.len() > last_word.len();
        let before_last = if has_prev_words {
            &trimmed[..trimmed.len() - last_word.len()]
        } else {
            ""
        };
        let mut prev_it = before_last.split_whitespace().rev();
        let prev_word_folded = prev_it
            .next()
            .map(orchestrator_runtime::autocomplete_usage::fold_spanish)
            .unwrap_or_default();
        let prev2_word_folded = prev_it
            .next()
            .map(orchestrator_runtime::autocomplete_usage::fold_spanish)
            .unwrap_or_default();
        let is_file_cue = (!prev_word_folded.is_empty() && is_file_action_cue_word(&prev_word_folded))
            || (is_file_connector_word(&prev_word_folded)
                && !prev2_word_folded.is_empty()
                && (is_file_action_cue_word(&prev2_word_folded) || has_code_or_file_intent(trimmed)));
        let looks_like_file_token = last_word.contains('_')
            || last_word.contains('.')
            || last_word.contains('/')
            || last_word.contains('-');
        let distinctive_freeform_file = !is_file_cue && !looks_like_file_token && last_word_chars >= 4;
        let min_tok_chars = if is_file_cue || looks_like_file_token { 2 } else { 3 };

        if last_word_chars >= min_tok_chars {
            let mut tok_cands: Vec<(i32, String)> = Vec::new();
            if has_prev_words || looks_like_file_token || distinctive_freeform_file {
                let mut push_file_list = |base_bonus: i32, list: &[String]| {
                    for rel in list {
                        let base = rel.rsplit('/').next().unwrap_or(rel);
                        if let Some(suffix) = strip_prefix_case_insensitive_suffix(base, last_word) {
                            let score = base_bonus - (base.len().min(60) as i32);
                            tok_cands.push((score, suffix));
                        } else if let Some(suffix) =
                            strip_prefix_case_insensitive_suffix(rel, last_word)
                        {
                            let score = (base_bonus - 20) - (rel.len().min(100) as i32);
                            tok_cands.push((score, suffix));
                        } else if let Some(suffix) = match_path_segment_suffix(rel, last_word) {
                            let score = (base_bonus - 10) - (rel.len().min(100) as i32);
                            tok_cands.push((score, suffix));
                        }
                    }
                };
                push_file_list(300, input.contextual.modified_files);
                if let Some(tidx) = input.turn_index {
                    push_file_list(280, &tidx.recent_files);
                }
                push_file_list(260, input.contextual.analyzed_files);

                if last_word_chars >= 3 {
                    let syms_cow: std::borrow::Cow<'_, [String]> =
                        if let Some(tidx) = input.turn_index {
                            std::borrow::Cow::Borrowed(&tidx.backtick_symbols)
                        } else if !input.contextual.last_ai_markdown.is_empty() {
                            std::borrow::Cow::Owned(extract_backtick_tokens(
                                input.contextual.last_ai_markdown,
                            ))
                        } else {
                            std::borrow::Cow::Borrowed(&[])
                        };
                    for sym in syms_cow.iter() {
                        if let Some(suffix) = strip_prefix_case_insensitive_suffix(sym, last_word) {
                            let score = 270 - (sym.len().min(60) as i32);
                            tok_cands.push((score, suffix));
                        }
                    }
                }
            }

            if (is_file_cue || looks_like_file_token || distinctive_freeform_file)
                && !input.workspace_files.is_empty()
            {
                let base_offset = if is_file_cue || looks_like_file_token { 210 } else { 155 };
                for rel in input.workspace_files {
                    let freq = input.usage.file_bonus(rel, input.now_secs).min(80);
                    let base = rel.rsplit('/').next().unwrap_or(rel);
                    if let Some(suffix) = strip_prefix_case_insensitive_suffix(base, last_word) {
                        if distinctive_freeform_file && !base.contains('.') {
                            continue;
                        }
                        let score = base_offset + freq - (base.len().min(80) as i32);
                        tok_cands.push((score, suffix));
                    } else if !distinctive_freeform_file
                        && let Some(suffix) = strip_prefix_case_insensitive_suffix(rel, last_word)
                    {
                        let score = (base_offset - 20) + freq - (rel.len().min(120) as i32);
                        tok_cands.push((score, suffix));
                    } else if !distinctive_freeform_file
                        && let Some(suffix) = match_path_segment_suffix(rel, last_word)
                    {
                        let score = (base_offset - 10) + freq - (rel.len().min(120) as i32);
                        tok_cands.push((score, suffix));
                    }
                }
            }

            tok_cands.sort_by(|a, b| b.0.cmp(&a.0));
            for (raw_sc, suffix) in tok_cands.into_iter().take(4) {
                let tier_score =
                    if distinctive_freeform_file && !is_file_cue && !looks_like_file_token {
                        260 + raw_sc.clamp(0, 140)
                    } else {
                        320 + raw_sc.clamp(0, 220)
                    };
                candidates.push((tier_score, suffix, SuggestionTier::FileCue));
            }
        }
    }

    // (4) Respuesta contextual directa al turno vivo del asistente (preguntas, errores, archivos tocados, plan).
    let short_live_cue = trimmed.split_whitespace().count() <= 2
        && input.turn_index.is_some_and(|t| t.has_error || !t.reply_questions.is_empty())
        && trimmed
            .split_whitespace()
            .next()
            .is_some_and(|w| {
                let clean = w.trim_end_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '!' | '?'));
                matches!(
                    orchestrator_runtime::autocomplete_usage::fold_spanish(clean).as_str(),
                    "si" | "no" | "hazlo" | "aplica" | "arregla" | "corrige" | "fix" | "yes"
                        | "apply" | "run"
                )
            });
    if input.contextual.has_ai_turn {
        // Bono moderado (+220): supera hábitos viejos/de otros proyectos y curado,
        // sin aplastar hábitos exactos recientes del mismo proyecto (520..700) ni plantillas.
        let live_bonus = if short_live_cue { 220 } else { 0 };
        for (raw_sc, suffix) in build_contextual_ghost_candidates(input.contextual, input.turn_index)
            .into_iter()
            .take(4)
        {
            candidates.push((180 + live_bonus + raw_sc, suffix, SuggestionTier::Contextual));
        }
    }

    // Detectar idioma del borrador actual para no mezclar ES/EN cuando el usuario escribe en otro idioma que la UI.
    let draft_prefer_es = orchestrator_runtime::autocomplete_usage::detect_draft_prefer_spanish(
        trimmed,
        "",
        input.contextual.prefer_spanish,
    );

    let wrong_lang_prose = |s: &str| {
        if draft_prefer_es {
            orchestrator_runtime::autocomplete_usage::is_likely_english_prose(s)
        } else {
            orchestrator_runtime::autocomplete_usage::is_likely_spanish_prose(s)
        }
    };

    // (5) Continuación por similitud / ancla (hábitos repetidos `count >= 2` o mismo proyecto <24h).
    if !is_slash && (trimmed_chars >= 3 || (has_space && last_word_chars >= 2)) {
        if let Some((raw_sc, suffix)) = input.usage.suggest_similar_phrase(
            trimmed,
            input.active_project_dir,
            input.now_secs,
        ) && !wrong_lang_prose(&suffix)
        {
            candidates.push((300 + raw_sc.clamp(0, 110), suffix, SuggestionTier::SimilarPhrase));
        }
        if !input.thread_user_phrases.is_empty() {
            let thread_scored: Vec<(String, i32)> = input
                .thread_user_phrases
                .iter()
                .enumerate()
                .map(|(ix, p)| (p.clone(), 110 - (ix as i32 * 6)))
                .collect();
            if let Some((raw_sc, suffix)) =
                orchestrator_runtime::autocomplete_usage::suggest_similar_in_phrases(
                    trimmed,
                    &thread_scored,
                )
                && !wrong_lang_prose(&suffix)
            {
                candidates.push((300 + raw_sc.clamp(0, 110), suffix, SuggestionTier::SimilarPhrase));
            }
        }
    }

    // (6a) Motor estadístico bilingüe ES/EN (Kneser-Ney 1..4 gramas + mini-store de proyecto + caché/skip-grams).
    if !is_slash
        && (ends_with_space || last_word_chars >= 2)
        && let Some(lm_pred) = input.usage.predict_bilingual_lm_in_project(
            input.current_line,
            input.active_project_dir,
            input.thread_user_phrases,
            input.contextual.last_ai_markdown,
            draft_prefer_es,
        )
        && !lm_pred.suffix.trim().is_empty()
    {
        candidates.push((lm_pred.score, lm_pred.suffix, SuggestionTier::BilingualLm));
    }

    // (6) Predictor Markov personal 2026 (interpolación trigrama+bigrama + contexto del turno + confianza).
    if !is_slash
        && (ends_with_space || last_word_chars >= 2)
        && let Some((markov_sc, markov)) = input.usage.predict_next_phrase_contextual_scored(
            trimmed,
            input.active_project_dir,
            input.turn_index,
            input.now_secs,
        )
        && !markov.trim().is_empty()
        && !wrong_lang_prose(&markov)
    {
        candidates.push((markov_sc, markov, SuggestionTier::Markov));
    }

    // (6b) Inflexión verbal activa ES/EN (`está corr` -> `iendo`, `is run` -> `ning`, `ha rot` -> `o`).
    if !is_slash && !ends_with_space && last_word_chars >= 2 {
        let prefix_before_last = input
            .current_line
            .get(..input.current_line.len().saturating_sub(last_word.len()))
            .unwrap_or("");
        let mut prev_iter = prefix_before_last.split_whitespace().rev();
        if let Some(prev1) = prev_iter.next() {
            let prev2 = prev_iter.next();
            if let Some(inflected_sfx) =
                orchestrator_runtime::predictive::inflect_partial_verb(
                    prev2,
                    prev1,
                    last_word,
                    draft_prefer_es,
                )
            {
                let prior_words: Vec<&str> = prefix_before_last.split_whitespace().collect();
                let full_word = format!("{last_word}{inflected_sfx}");
                let tense_ok = if draft_prefer_es {
                    orchestrator_runtime::predictive::sentence_tense_coherence(
                        &prior_words,
                        &full_word,
                    ) > -80
                } else {
                    orchestrator_runtime::predictive::english_sentence_tense_coherence(
                        &prior_words,
                        &full_word,
                    ) > -80
                };
                if tense_ok {
                    candidates.push((295, inflected_sfx, SuggestionTier::Morphology));
                }
            }
        }
    }

    // (7) Predictor bilingüe (ES + EN) de cláusulas y colocaciones a mitad o inicio de oración.
    if !is_slash
        && (ends_with_space || last_word_chars >= 2)
        && let Some(mid_clause) =
            orchestrator_runtime::autocomplete_usage::suggest_bilingual_continuation(
                input.current_line,
                "",
                draft_prefer_es,
                is_non_dev_chat,
            )
    {
        candidates.push((280, mid_clause, SuggestionTier::Bilingual));
    }

    // (8) Completado de palabra contextual (>= 3 chars, o >= 2 chars a mitad de oración)
    //     + encadenado automático de frase obvia multi-palabra si existe continuación clara.
    if !is_slash && !ends_with_space && (last_word_chars >= 3 || (has_space && last_word_chars >= 2))
    {
        let prefix_before_last = input
            .current_line
            .get(..input.current_line.len().saturating_sub(last_word.len()))
            .unwrap_or("");
        if let Some(tidx) = input.turn_index {
            let folded_last = orchestrator_runtime::autocomplete_usage::fold_spanish(last_word);
            let mut prev_iter = prefix_before_last.split_whitespace().rev();
            let prev1 = prev_iter.next();
            let prev2 = prev_iter.next();
            if let Some(word_sfx) =
                tidx.complete_domain_word_contextual(prev2, prev1, &folded_last, last_word_chars)
                && (last_word_chars >= 3 || word_sfx.chars().count() >= 3)
            {
                let full_candidate = format!("{last_word}{word_sfx}");
                let wrong_lang_word = if draft_prefer_es {
                    orchestrator_runtime::autocomplete_usage::is_likely_english_only_word(
                        &full_candidate,
                    )
                } else {
                    orchestrator_runtime::autocomplete_usage::is_likely_spanish_only_word(
                        &full_candidate,
                    )
                };
                if !wrong_lang_word {
                    if let Some(phrase_tail) =
                        orchestrator_runtime::predictive::predict_obvious_phrase_after_word(
                            prefix_before_last,
                            &full_candidate,
                            draft_prefer_es,
                        )
                    {
                        candidates.push((
                            274,
                            format!("{word_sfx}{phrase_tail}"),
                            SuggestionTier::DomainWord,
                        ));
                    }
                    candidates.push((265, word_sfx, SuggestionTier::DomainWord));
                }
            }
        }
        if let Some(word_sfx) =
            orchestrator_runtime::autocomplete_usage::complete_word_in_context(
                input.current_line,
                if input.turn_index.is_some() {
                    ""
                } else {
                    input.contextual.last_ai_markdown
                },
                draft_prefer_es,
                is_non_dev_chat,
            )
        {
            let full_word = format!("{last_word}{word_sfx}");
            if let Some(phrase_tail) =
                orchestrator_runtime::predictive::predict_obvious_phrase_after_word(
                    prefix_before_last,
                    &full_word,
                    draft_prefer_es,
                )
            {
                candidates.push((
                    268,
                    format!("{word_sfx}{phrase_tail}"),
                    SuggestionTier::DomainWord,
                ));
            }
            candidates.push((255, word_sfx, SuggestionTier::DomainWord));
        }
    }

    // (8b) N-gramas base embebidos ES/EN (cold-start natural desde el día 1, no bloqueado por `suppress_canned_mid_sentence`).
    // Las continuaciones multi-palabra (frase por delante) superan ligeramente al completado de 1 sola palabra (265).
    if !is_slash
        && (ends_with_space || last_word_chars >= 2)
        && let Some(base_pred) = orchestrator_runtime::predictive::predict_base_ngram(
            input.current_line,
            draft_prefer_es,
        )
    {
        let base_score = if base_pred.contains(' ') { 270 } else { 240 };
        candidates.push((base_score, base_pred, SuggestionTier::BaseNgram));
    }

    // (9) Contexto de chat nuevo (sin turno IA previo) + frase reciente `count == 1`.
    if !input.contextual.has_ai_turn {
        for (raw_sc, suffix) in build_contextual_ghost_candidates(input.contextual, input.turn_index)
            .into_iter()
            .take(3)
        {
            candidates.push((60 + raw_sc, suffix, SuggestionTier::Contextual));
        }
    }
    if !is_slash && trimmed_chars >= 3 {
        let folded_query = orchestrator_runtime::autocomplete_usage::fold_spanish(trimmed);
        if let Some((raw_sc, suffix)) = input.usage.best_phrase_match_min_count(
            &folded_query,
            trimmed_chars,
            input.active_project_dir,
            input.now_secs,
            1,
        ) {
            candidates.push((220 + raw_sc.clamp(0, 60), suffix, SuggestionTier::RecentPhrase));
        }
    }

    // (10) Diccionario curado compacto ES/EN (cold start).
    // Silence > generic slop: once the user has rich personal history (>= 12 phrases), suppress
    // mid-sentence cold-start curated guesses unless the user is at the start of a prompt.
    let suppress_canned_mid_sentence = (has_space && input.usage.phrases.len() >= 12 && !input.contextual.has_error)
        || input.usage.lm_tokens_for(draft_prefer_es) >= 2_000;
    if !is_slash && !suppress_canned_mid_sentence && (ends_with_space || last_word_chars >= 2) {
        let curated = if is_non_dev_chat {
            orchestrator_runtime::autocomplete_usage::curated_general_fallback_suggestion(
                trimmed,
                draft_prefer_es,
            )
        } else {
            orchestrator_runtime::autocomplete_usage::curated_fallback_suggestion(
                trimmed,
                draft_prefer_es,
            )
        };
        if let Some(sfx) = curated {
            candidates.push((150, sfx, SuggestionTier::Curated));
        }
    }

    // Calibración adaptativa por tier (Beta-Bernoulli), orden descendente y gate de coste de interacción.
    let max_clause_chars = input
        .usage
        .style_profile
        .effective_max_clause_chars(&input.usage.telemetry);
    for (score, _, tier) in &mut candidates {
        *score += input.usage.tier_score_adjustment(*tier);
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.is_curated().cmp(&b.2.is_curated())));
    let known_symbols: &[String] = input
        .turn_index
        .map_or(&[], |t| t.backtick_symbols.as_slice());
    let known_files: &[String] = input
        .turn_index
        .map_or(&[], |t| t.recent_files.as_slice());
    for (adj_score, raw_suffix, tier) in candidates {
        let exempt_from_lang_guard = is_slash
            || trimmed.starts_with('@')
            || matches!(
                tier,
                SuggestionTier::SlashArg | SuggestionTier::Entity | SuggestionTier::FileCue
            );
        if !exempt_from_lang_guard
            && orchestrator_runtime::predictive::suggestion_violates_language(
                input.current_line,
                &raw_suffix,
                draft_prefer_es,
                known_symbols,
                known_files,
            )
        {
            continue;
        }
        let tier_clause_limit = match tier {
            SuggestionTier::PhrasePrefix
            | SuggestionTier::ThreadPhrase
            | SuggestionTier::Template => max_clause_chars.max(84),
            _ => max_clause_chars,
        };
        let truncated = if !is_slash
            && !trimmed.starts_with('@')
            && raw_suffix.chars().count() > tier_clause_limit
        {
            orchestrator_runtime::predictive::truncate_ghost_to_clause(
                &raw_suffix,
                tier_clause_limit,
            )
        } else if !is_slash
            && !trimmed.starts_with('@')
            && !matches!(
                tier,
                SuggestionTier::SlashArg | SuggestionTier::Entity | SuggestionTier::FileCue
            )
        {
            orchestrator_runtime::predictive::trim_dangling_ghost_end(&raw_suffix)
        } else {
            raw_suffix
        };
        let suffix = input
            .usage
            .style_profile
            .adapt_suffix_casing(trimmed, &truncated, tier);
        let suffix_chars = suffix.chars().count();
        if !suffix.is_empty()
            && !input.usage.is_suggestion_suppressed(trimmed, &suffix)
            && orchestrator_runtime::predictive::passes_interaction_cost_gate(
                tier,
                adj_score,
                suffix_chars,
                input.usage.session_consecutive_rejects,
                input.usage.tier_calibration_entry(tier),
            )
        {
            return (Some(suffix), Some(tier));
        }
    }

    (None, None)
}
