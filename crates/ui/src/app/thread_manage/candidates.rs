use super::*;

#[cfg(test)]
pub(super) fn build_contextual_ghost_suggestion(ctx: &ContextualAutocompleteInput<'_>) -> Option<String> {
    build_contextual_ghost_candidates(ctx, None)
        .into_iter()
        .next()
        .map(|(_, suffix)| suffix)
}

fn strip_short_lead_in(trimmed: &str) -> Option<&str> {
    const LEAD_INS: &[&str] = &[
        "por favor, ",
        "por favor ",
        "please, ",
        "please ",
        "ahora, ",
        "ahora ",
        "oye, ",
        "oye ",
        "hey, ",
        "hey ",
        "now, ",
        "now ",
        "y ",
    ];
    for &prefix in LEAD_INS {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            let rest = rest.trim_start();
            if rest.chars().count() >= 2 {
                return Some(rest);
            }
        }
    }
    None
}

fn match_contextual_phrase_suffix(
    phrase: &str,
    folded_query: &str,
    query_chars: usize,
    prior_user_folded: &HashSet<String>,
) -> Option<String> {
    let folded_phrase = orchestrator_runtime::autocomplete_usage::fold_spanish(phrase);
    if prior_user_folded.contains(&folded_phrase) {
        return None;
    }
    if folded_phrase.starts_with(folded_query) && phrase.chars().count() > query_chars + 1 {
        let sfx: String = phrase.chars().skip(query_chars).collect();
        if !sfx.is_empty() {
            return Some(sfx);
        }
    } else if let Some(comma_idx) = phrase.find(", ")
        && comma_idx <= 6
    {
        let mut comma_less = String::with_capacity(phrase.len() - 1);
        comma_less.push_str(&phrase[..comma_idx]);
        comma_less.push_str(&phrase[comma_idx + 1..]);
        let folded_less = orchestrator_runtime::autocomplete_usage::fold_spanish(&comma_less);
        if !prior_user_folded.contains(&folded_less)
            && folded_less.starts_with(folded_query)
            && comma_less.chars().count() > query_chars + 1
        {
            let sfx: String = comma_less.chars().skip(query_chars).collect();
            if !sfx.is_empty() {
                return Some(sfx);
            }
        }
    }
    None
}

pub(super) fn build_contextual_ghost_candidates(
    ctx: &ContextualAutocompleteInput<'_>,
    turn_index: Option<&orchestrator_runtime::predictive::TurnPredictionIndex>,
) -> Vec<(i32, String)> {
    let trimmed_chars = ctx.trimmed.chars().count();
    if trimmed_chars < 2 {
        return Vec::new();
    }
    let folded_query = orchestrator_runtime::autocomplete_usage::fold_spanish(ctx.trimmed);
    let lead_in_query: Option<(String, usize)> = strip_short_lead_in(ctx.trimmed).map(|rest| {
        (
            orchestrator_runtime::autocomplete_usage::fold_spanish(rest),
            rest.chars().count(),
        )
    });

    // Language bias: prioritize the user's current draft language (EN vs ES), then last reply, then UI language.
    // Sample a bounded window of `last_ai_markdown` (head 2KB + tail 4KB) to avoid cloning 100KB replies per keystroke.
    let ai_sample: std::borrow::Cow<'_, str> = if ctx.last_ai_markdown.len() <= 6_144 {
        std::borrow::Cow::Borrowed(ctx.last_ai_markdown)
    } else {
        let head_end = clamp_char_boundary(ctx.last_ai_markdown, 2_048);
        let tail_start = clamp_char_boundary(ctx.last_ai_markdown, ctx.last_ai_markdown.len() - 4_096);
        let mut s = String::with_capacity(6_160);
        s.push_str(&ctx.last_ai_markdown[..head_end]);
        s.push('\n');
        s.push_str(&ctx.last_ai_markdown[tail_start..]);
        std::borrow::Cow::Owned(s)
    };
    let ai_low = ai_sample.to_lowercase();
    let effective_es = orchestrator_runtime::autocomplete_usage::detect_draft_prefer_spanish(
        ctx.trimmed,
        &ai_sample,
        ctx.prefer_spanish,
    );
    let es_bonus: i32 = if effective_es { 12 } else { 0 };
    let en_bonus: i32 = if !effective_es { 12 } else { 0 };

    let mut candidates: Vec<(i32, String)> = Vec::new();

    if ctx.has_ai_turn {
        // 1. Direct reply candidates derived from assistant's questions & offered options.
        //    Reuse pre-computed `TurnPredictionIndex::reply_questions` when available (zero re-parse).
        if let Some(tidx) = turn_index {
            if !tidx.reply_questions.is_empty() {
                let has_numbered = tidx
                    .reply_questions
                    .iter()
                    .any(|(_, r)| r.starts_with("opción 1:") || r.starts_with("option 1:"));
                candidates.extend(tidx.reply_questions.iter().cloned());
                if has_numbered {
                    candidates.push((258 + es_bonus, "vamos con la opción 1".into()));
                    candidates.push((256 + es_bonus, "vamos con la opción 2".into()));
                    candidates.push((255 + es_bonus, "aplica ambas opciones".into()));
                    candidates.push((258 + en_bonus, "go with option 1".into()));
                    candidates.push((256 + en_bonus, "go with option 2".into()));
                    candidates.push((255 + en_bonus, "apply both options".into()));
                }
                candidates.push((252 + es_bonus, "sí, hazlo por favor".into()));
                candidates.push((250 + es_bonus, "sí, adelante y verifica".into()));
                candidates.push((248 + es_bonus, "no, mejor ".into()));
                candidates.push((252 + en_bonus, "yes, go ahead".into()));
                candidates.push((250 + en_bonus, "yes, apply it and verify".into()));
                candidates.push((248 + en_bonus, "no, instead ".into()));
            } else if ai_sample.contains('?') {
                candidates.push((252 + es_bonus, "sí, hazlo por favor".into()));
                candidates.push((250 + es_bonus, "sí, adelante y verifica".into()));
                candidates.push((248 + es_bonus, "no, mejor ".into()));
                candidates.push((252 + en_bonus, "yes, go ahead".into()));
                candidates.push((250 + en_bonus, "yes, apply it and verify".into()));
                candidates.push((248 + en_bonus, "no, instead ".into()));
            }
        } else {
            candidates.extend(extract_reply_questions_and_options(
                ctx.last_ai_markdown,
                es_bonus,
                en_bonus,
            ));
        }

        // 1b. Proposed plan / options confirmation.
        let proposed_plan = [
            "plan",
            "paso 1",
            "step 1",
            "propuesta",
            "proposal",
            "¿quieres",
            "would you like",
            "should i",
            "¿aplicamos",
        ]
        .iter()
        .any(|kw| ai_low.contains(kw));
        if proposed_plan {
            candidates.push((254 + es_bonus, "sí, aplica los cambios".into()));
            candidates.push((254 + en_bonus, "yes, apply the changes".into()));
        }

        // 2. Error recovery follow-ups (explicit error turn, terminal build/test failure via
        //    `TurnPredictionIndex::has_error`, OR failure text in reply).
        let ai_mentions_error = [
            "error[e",
            "test result: failed",
            "compilation failed",
            "build failed",
            "falló",
            "errores de compilación",
            "traceback",
            "panicked at",
        ]
        .iter()
        .any(|kw| ai_low.contains(kw));
        if ctx.has_error || turn_index.is_some_and(|t| t.has_error) || ai_mentions_error {
            for p in [
                "corrige este error y vuelve a verificar",
                "arregla los errores y verifica",
                "explica por qué ocurrió este error",
                "intenta resolverlo con otro enfoque",
                "muéstrame la causa raíz del error",
            ] {
                candidates.push((240 + es_bonus, p.to_string()));
            }
            for p in [
                "fix this error and verify again",
                "fix the errors and verify",
                "explain why this error happened",
                "try solving it with another approach",
                "show me the root cause of the error",
            ] {
                candidates.push((240 + en_bonus, p.to_string()));
            }
        }

        // 3. Unfinished task plan next step.
        if let Some(step) = ctx.next_plan_step {
            candidates.push((236 + es_bonus, format!("continúa con: {step}")));
            candidates.push((234 + es_bonus, format!("haz el siguiente paso: {step}")));
            candidates.push((230 + es_bonus, "termina los pasos pendientes".into()));
            candidates.push((236 + en_bonus, format!("continue with: {step}")));
            candidates.push((234 + en_bonus, format!("do the next step: {step}")));
            candidates.push((230 + en_bonus, "finish the remaining steps".into()));
        }

        // 4. Modified / diff files in the active chat.
        let primary_mod = ctx
            .modified_files
            .first()
            .map(String::as_str)
            .or_else(|| turn_index.and_then(|t| t.recent_files.first().map(String::as_str)));
        if let Some(first_mod) = primary_mod {
            let fname = first_mod.rsplit('/').next().unwrap_or(first_mod);
            for p in [
                format!("revisa los cambios en {fname}"),
                format!("ajusta {fname} para que "),
                format!("muéstrame el diff de {fname}"),
                format!("revierte los cambios en {fname}"),
                "corre los tests y sube los cambios".to_string(),
                "corre los tests para verificar los cambios".to_string(),
                "haz commit y push de estos cambios".to_string(),
                "compila e instala para probarlo".to_string(),
            ] {
                candidates.push((225 + es_bonus, p));
            }
            for p in [
                format!("review the changes in {fname}"),
                format!("adjust {fname} so that "),
                format!("show me the diff for {fname}"),
                format!("revert the changes in {fname}"),
                "run the tests and push the changes".to_string(),
                "run the tests to verify these changes".to_string(),
                "commit and push these changes".to_string(),
                "build and test the changes".to_string(),
            ] {
                candidates.push((225 + en_bonus, p));
            }
        } else if let Some(first_an) = ctx.analyzed_files.first() {
            // 5. Analyzed files (research/inspection turn without edits yet).
            let fname = first_an.rsplit('/').next().unwrap_or(first_an);
            for p in [
                format!("aplica los cambios en {fname}"),
                format!("explica cómo funciona {fname}"),
                format!("busca problemas en {fname}"),
                format!("refactoriza {fname} para "),
            ] {
                candidates.push((212 + es_bonus, p));
            }
            for p in [
                format!("apply the changes in {fname}"),
                format!("explain how {fname} works"),
                format!("check {fname} for issues"),
                format!("refactor {fname} to "),
            ] {
                candidates.push((212 + en_bonus, p));
            }
        }

        // 6. Topic-aware follow-ups derived from the assistant's latest response.
        let ui_topic = [
            "sidebar", "panel", "rounded", "glass", "layout", "botón", "boton", "button",
            "margen", "estilo", "color", "diseño", "css", "ui",
        ]
        .iter()
        .any(|kw| ai_low.contains(kw));
        if ui_topic {
            for p in [
                "ajusta el diseño para que sea más coherente",
                "cambia el estilo y el espaciado de ",
                "hazlo más limpio y minimalista",
                "quita los elementos que sobran en ",
            ] {
                candidates.push((202 + es_bonus, p.to_string()));
            }
            for p in [
                "adjust the layout for better visual coherence",
                "refine the spacing and style of ",
                "make it cleaner and more minimal",
            ] {
                candidates.push((202 + en_bonus, p.to_string()));
            }
        }

        let git_topic = [
            "commit", "push", "pull request", "pr #", "branch", "cargo", "build", "merge",
        ]
        .iter()
        .any(|kw| ai_low.contains(kw));
        if git_topic {
            for p in [
                "haz commit y push al PR",
                "verifica que pasen todos los tests",
                "actualiza el pull request con estos cambios",
                "compila en release e instala la app",
            ] {
                candidates.push((202 + es_bonus, p.to_string()));
            }
            for p in [
                "commit and push to the PR",
                "verify all tests pass",
                "update the pull request with these changes",
                "build release and install the app",
            ] {
                candidates.push((202 + en_bonus, p.to_string()));
            }
        }

        // 7. General next-step follow-ups appropriate for any assistant response.
        for p in [
            "resume esto en 3 puntos clave",
            "profundiza más en ",
            "dame un ejemplo concreto",
            "hazlo más corto y directo",
            "aplica esto directamente",
            "qué alternativas tenemos para ",
            "optimiza esto para que ",
            "explícame paso a paso ",
            "agrega también ",
            "elimina ",
            "cambia ",
        ] {
            candidates.push((175 + es_bonus, p.to_string()));
        }
        for p in [
            "summarize this in 3 key points",
            "go deeper into ",
            "give me a concrete example",
            "make it shorter and more direct",
            "apply this directly",
            "what alternatives do we have for ",
            "optimize this so that ",
            "explain step by step ",
            "also add ",
            "remove ",
        ] {
            candidates.push((175 + en_bonus, p.to_string()));
        }
    } else if let Some(proj) = ctx.project_label {
        // Brand-new chat inside a project.
        for p in [
            format!("analiza la estructura de {proj}"),
            format!("busca en {proj} dónde se maneja "),
            format!("revisa los cambios pendientes en {proj}"),
            "ayúdame a implementar ".to_string(),
            "optimiza el rendimiento de ".to_string(),
        ] {
            candidates.push((182 + es_bonus, p));
        }
        for p in [
            format!("analyze the structure of {proj}"),
            format!("search {proj} for where "),
            format!("review pending changes in {proj}"),
            "help me implement ".to_string(),
            "optimize performance of ".to_string(),
        ] {
            candidates.push((182 + en_bonus, p));
        }
    } else {
        // Brand-new general / personal assistant chat.
        for p in [
            "ayúdame a redactar ",
            "resume este texto: ",
            "explícame de forma sencilla ",
            "haz un plan paso a paso para ",
        ] {
            candidates.push((172 + es_bonus, p.to_string()));
        }
        for p in [
            "help me draft ",
            "summarize this text: ",
            "explain simply ",
            "make a step-by-step plan for ",
        ] {
            candidates.push((172 + en_bonus, p.to_string()));
        }
    }

    let min_score_for_len = if trimmed_chars == 2 && ctx.has_ai_turn {
        248
    } else {
        0
    };
    let mut matched: Vec<(i32, String)> = Vec::new();
    for (score, phrase) in candidates {
        if score < min_score_for_len {
            continue;
        }
        if let Some(sfx) =
            match_contextual_phrase_suffix(&phrase, &folded_query, trimmed_chars, ctx.prior_user_folded)
        {
            matched.push((score, sfx));
        } else if let Some((ref lead_folded, lead_chars)) = lead_in_query
            && (lead_chars >= 3 || score >= 240)
            && let Some(sfx) = match_contextual_phrase_suffix(
                &phrase,
                lead_folded,
                lead_chars,
                ctx.prior_user_folded,
            )
        {
            matched.push((score - 4, sfx));
        }
    }
    matched.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen_sfx = HashSet::<String>::new();
    matched.retain(|(_, sfx)| seen_sfx.insert(sfx.to_ascii_lowercase()));
    matched
}
