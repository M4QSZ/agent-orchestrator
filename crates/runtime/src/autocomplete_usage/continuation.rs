use super::*;

/// Continuaciones naturales de mitad de oración y colocaciones frecuentes (ES + EN).
/// Se evalúa sobre la cláusula final del borrador (tras `.`, `,`, `;`, `?`, `!`, `\n`), tanto
/// tras espacio final (`"necesito que "`) como a mitad de una palabra (`"sin rom"`).
const MID_CLAUSE_DEV_ES: &[(&str, &str)] = &[
    ("me avisas cuando", "esté listo"),
    ("avisame cuando", "termine de compilar"),
    ("lo antes", "posible"),
    ("paso a", "paso"),
    ("sin romper", "compatibilidad ni tests existentes"),
    ("sin tener que", "escribirlo todo manualmente"),
    ("necesito que mejores", "el rendimiento y la precisión"),
    ("necesito que arregles", "este error y verifiques"),
    ("necesito que revises", "los cambios y corras los tests"),
    ("necesito que", "revises y arregles esto"),
    ("quiero que lo", "arregles y lo subas"),
    ("quiero que", "arregles esto y lo verifiques"),
    ("quiero ver", "si realmente funciona bien"),
    ("arreglalo y", "súbelo a git"),
    ("arregla esto y", "corre los tests"),
    ("asegurate de que", "pasen todos los tests"),
    ("asegurate de", "que funcione en Windows, macOS y Linux"),
    ("que se puede", "mejorar en rendimiento y consumo"),
    ("que pasa si", "cambiamos este comportamiento"),
    ("para que sea", "más rápido y consuma menos"),
    ("para que funcione", "en Windows, macOS y Linux"),
    ("para ver si", "funciona correctamente"),
    ("para que", "funcione mejor y más rápido"),
    ("antes de", "hacer commit y push"),
    ("despues de", "verificar que pasen los tests"),
    ("como funciona", "este módulo paso a paso"),
    ("como puedo", "hacer para que funcione mejor"),
    ("como hago", "para mejorar esta parte"),
    ("por ejemplo", "si quiero hacer esto"),
    ("por que esta", "fallando esto"),
    ("por que no", "funciona como debería"),
    ("por que", "ocurre este error"),
    ("donde esta", "definido y dónde se usa"),
    ("no hay forma", "de mejorar esta parte"),
    ("no hay manera", "de que funcione así"),
    ("hay alguna forma", "de hacerlo más rápido y limpio"),
    ("en cuanto", "estará listo esto"),
    ("cuanto tarda", "en compilar y terminar"),
    ("cuanto peso", "le suma a la app"),
    ("tiene sentido", "hacerlo de esta forma"),
    ("se puede", "mejorar todavía más"),
    ("no se si", "conviene cambiar esta parte"),
    ("no me deja", "hacer esto correctamente"),
    ("creo que", "es mejor hacerlo así"),
    ("parece que", "todavía falta ajustar esto"),
    ("me gustaria", "que funcione más fluido y preciso"),
    ("al menos", "una frase completa por delante"),
    ("lo que quiero", "es que sea más preciso"),
    ("lo que pasa", "es que no coincide con el contexto"),
    ("el problema es", "que no respeta el idioma"),
    ("ahora mismo", "está funcionando así"),
    ("todavia no", "se ha probado esa parte"),
    ("ya esta", "listo para probar"),
    ("vale entonces", "aplica los cambios y verifica"),
    ("bueno entonces", "vamos a probarlo así"),
    ("si quieres", "puedes hacerlo ahora"),
    ("si puedes", "mejora también esta parte"),
    ("tengo un problema", "con esta parte del código"),
    ("tengo una duda", "sobre cómo funciona esto"),
    ("hay un error", "al ejecutar esta parte"),
    ("dime si", "falta algo más por revisar"),
    ("puedes hacer", "que sea más natural y preciso"),
    ("ademas de", "esto también revisa los tests"),
    ("mas o menos", "cuánto tiempo tarda esto"),
    ("en español", "y sin mezclar palabras en inglés"),
    ("haz un plan", "paso a paso antes de editar"),
    ("haz una auditoria", "de rendimiento, memoria y bugs"),
    ("sube la", "actualización a git"),
    ("sube los", "cambios a main"),
    ("corre los", "tests y verifica que pasen"),
    ("ejecuta los", "tests y reporta el resultado"),
    ("y verifica que", "no haya regresiones"),
    ("y verifica", "con cargo test"),
    ("y sube", "los cambios a main"),
    ("y corre", "los tests"),
    ("y agrega", "pruebas unitarias"),
    ("sistema de prediccion", "en el texto"),
    ("sistema de", "predicción de texto"),
    ("consumo de", "RAM, CPU y batería"),
    ("manejo de", "errores y casos borde"),
    ("pruebas unitarias", "para cubrir este cambio"),
    ("interfaz de", "usuario más limpia y rápida"),
    ("en tiempo", "real sin bloquear la UI"),
    ("no pares hasta", "completar y verificar todo"),
    ("en vez de", "duplicar lógica"),
    ("en lugar de", "reemplazarlo por completo"),
    ("puedes revisar", "los cambios y correr los tests"),
    ("puedes mejorar", "el rendimiento y la calidad"),
    ("mejora el", "rendimiento y la precisión"),
    ("mejora la", "velocidad y experiencia de uso"),
    ("mejorar el", "rendimiento y la precisión"),
    ("mejorar la", "velocidad y experiencia de uso"),
    ("tambien debe", "funcionar en inglés y español"),
    ("tambien agrega", "tests unitarios"),
    ("a ver si", "pasan todos los tests"),
    ("me sale", "este error al ejecutar"),
    ("no funciona", "correctamente en Windows"),
];

const MID_CLAUSE_DEV_EN: &[(&str, &str)] = &[
    ("let me know when", "it's ready"),
    ("as soon as", "possible"),
    ("step by", "step"),
    ("without breaking", "existing behavior or tests"),
    ("i need you to", "fix this and run the tests"),
    ("i want you to", "review this and apply the fix"),
    ("make sure all", "tests pass without warnings"),
    ("make sure it", "works on Windows, macOS, and Linux"),
    ("make sure", "all tests pass and nothing regresses"),
    ("so that it", "runs faster and uses less memory"),
    ("so that", "it works cleanly across all platforms"),
    ("before", "committing and pushing"),
    ("after", "verifying all tests pass"),
    ("and push", "the changes to main"),
    ("and run", "the unit tests"),
    ("and verify", "that everything passes"),
    ("and add", "unit tests covering edge cases"),
    ("why is this", "failing"),
    ("how does this", "work step by step"),
    ("where is this", "defined and called"),
    ("add unit", "tests for this change"),
    ("fix the", "error and run the tests"),
    ("review the", "changes and flag any issues"),
    ("optimize the", "performance and memory usage"),
    ("improve the", "predictive text quality and speed"),
    ("instead of", "duplicating the logic"),
    ("don't stop until", "everything is fixed and verified"),
    ("across", "Windows, macOS, and Linux"),
    ("in real", "time without blocking the UI"),
    ("can you also", "add unit tests for this"),
    ("can you", "review the changes and verify"),
    ("could you", "check why this is failing"),
    ("please fix", "the issue and run the tests"),
    ("check if", "there are any regressions"),
    ("for example", "if I want to do this"),
    ("is there any way", "to make this faster and cleaner"),
    ("no way to", "make this work properly"),
    ("how long will", "it take to finish"),
    ("what happens if", "we change this behavior"),
    ("how can i", "improve this part"),
    ("how do i", "make this work cleanly"),
    ("i think", "it is better to do it this way"),
    ("it seems like", "this still needs a small fix"),
    ("i would like", "it to feel smoother and more accurate"),
    ("at least", "a full phrase ahead"),
    ("to see if", "it works as expected"),
    ("what i want", "is for it to be more accurate"),
    ("the problem is", "that it ignores the context"),
    ("without having to", "type everything manually"),
    ("more or less", "how long does this take"),
    ("right now", "it is behaving like this"),
    ("not yet", "tested on this branch"),
    ("if you want", "we can apply it right now"),
    ("if you can", "also improve this part"),
    ("does it make sense", "to do it this way"),
    ("i have a problem", "with this part of the code"),
    ("i have a question", "about how this works"),
    ("there is an error", "when I try to run this"),
    ("let me know if", "anything else is missing"),
    ("can you make it", "work in both English and Spanish"),
    ("it should", "work cleanly without errors"),
    ("we still need to", "add tests and verify"),
    ("in english", "without mixing Spanish words"),
];

const MID_CLAUSE_GENERAL_ES: &[(&str, &str)] = &[
    ("me avisas cuando", "esté listo"),
    ("avisame cuando", "esté listo"),
    ("lo antes", "posible"),
    ("paso a", "paso"),
    ("en 3 puntos", "clave"),
    ("de forma", "clara y concisa"),
    ("por ejemplo", "en este caso"),
    ("no hay forma", "de mejorar esto"),
    ("como puedo", "hacer esto más fácil"),
    ("que pasa si", "probamos otra opción"),
    ("creo que", "es mejor hacerlo así"),
    ("me gustaria", "que fuera más claro y natural"),
    ("para ver si", "queda mejor así"),
    ("sin tener que", "repetirlo todo"),
    ("al menos", "un par de opciones claras"),
    ("tiene sentido", "hacerlo de esta manera"),
    ("necesito que", "me ayudes a redactar esto"),
    ("quiero que", "sea más corto y directo"),
    ("para que", "quede más claro y natural"),
    ("en vez de", "sonar tan formal"),
    ("dame 3", "opciones breves"),
];

const MID_CLAUSE_GENERAL_EN: &[(&str, &str)] = &[
    ("let me know when", "it's ready"),
    ("as soon as", "possible"),
    ("step by", "step"),
    ("in 3 key", "bullet points"),
    ("more clearly", "and concisely"),
    ("i need you to", "help me draft a clear reply"),
    ("make sure", "it sounds natural and concise"),
    ("so that", "it is easier to read"),
    ("instead of", "sounding too formal"),
    ("give me 3", "short options"),
    ("for example", "in this case"),
    ("is there any way", "to make this simpler"),
    ("what happens if", "we try another approach"),
    ("i think", "it is clearer this way"),
    ("i would like", "it to sound more natural"),
    ("to see if", "it reads better"),
    ("without having to", "rewrite everything"),
    ("at least", "a couple of clear options"),
    ("does it make sense", "to structure it this way"),
];

fn match_mid_clause_table(
    clause: &str,
    ends_with_space: bool,
    table: &[(&str, &str)],
) -> Option<(usize, String)> {
    let spans = extract_word_spans(clause);
    if spans.is_empty() {
        return None;
    }
    let mut best: Option<(usize, String)> = None;
    if ends_with_space {
        // Try longest matching trigger suffix (up to 4 trailing words).
        let max_k = spans.len().min(4);
        for k in (1..=max_k).rev() {
            let tail_key = spans[spans.len() - k..]
                .iter()
                .map(|w| w.folded.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            for &(trigger, cont) in table {
                if trigger == tail_key {
                    let priority = k * 100 + trigger.len();
                    if best.as_ref().is_none_or(|(p, _)| priority > *p) {
                        best = Some((priority, cont.to_string()));
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
    } else {
        // User is halfway through typing either the last word of a trigger OR the first word of a continuation.
        let last = spans.last()?;
        if last.end_byte != clause.len() {
            return None;
        }
        let last_chars = last.raw.chars().count();
        if last_chars < 2 {
            return None;
        }
        // Case 1: Previous 1..=3 words match `trigger` and `last` prefixes the continuation's first word.
        if spans.len() >= 2 {
            let prev_spans = &spans[..spans.len() - 1];
            let max_k = prev_spans.len().min(3);
            for k in (1..=max_k).rev() {
                let prev_key = prev_spans[prev_spans.len() - k..]
                    .iter()
                    .map(|w| w.folded.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                for &(trigger, cont) in table {
                    if trigger != prev_key {
                        continue;
                    }
                    let cont_folded = fold_spanish(cont);
                    if cont_folded.starts_with(&last.folded)
                        && cont.chars().count() > last_chars + 1
                    {
                        let suffix: String = cont.chars().skip(last_chars).collect();
                        if !suffix.is_empty() {
                            let priority = k * 120 + last_chars * 10;
                            if best.as_ref().is_none_or(|(p, _)| priority > *p) {
                                best = Some((priority, suffix));
                            }
                        }
                    }
                }
                if best.is_some() {
                    break;
                }
            }
        }
        // Case 2: Trailing 1..=3 words prefix the full `"<trigger> <cont>"` phrase (e.g. `"sin rom"` -> `"per compatibilidad..."`).
        if best.is_none() {
            let max_k = spans.len().min(3);
            for k in (1..=max_k).rev() {
                let tail_key = spans[spans.len() - k..]
                    .iter()
                    .map(|w| w.folded.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let tail_chars = tail_key.chars().count();
                if tail_chars < 4 {
                    continue;
                }
                for &(trigger, cont) in table {
                    let full = format!("{trigger} {cont}");
                    let full_folded = fold_spanish(&full);
                    if full_folded.starts_with(&tail_key) && full.chars().count() > tail_chars + 2 {
                        // Compute exact suffix after the user's partial last word.
                        if let Some(trig_rest) = trigger.strip_prefix(&tail_key) {
                            let suffix = if trig_rest.is_empty() {
                                format!(" {cont}")
                            } else {
                                format!("{trig_rest} {cont}")
                            };
                            let priority = k * 80 + tail_chars;
                            if best.as_ref().is_none_or(|(p, _)| priority > *p) {
                                best = Some((priority, suffix));
                            }
                        }
                    }
                }
                if best.is_some() {
                    break;
                }
            }
        }
    }
    best
}

/// Returns `true` if a `.` at byte offset `dot_idx` is a real sentence/clause boundary
/// (at end-of-string or followed by whitespace), preserving internal dots in filenames
/// and versions like `composer.rs`, `Cargo.toml`, or `v0.2.199`.
fn is_sentence_dot_boundary(text: &str, dot_idx: usize) -> bool {
    text[dot_idx + 1..]
        .chars()
        .next()
        .is_none_or(char::is_whitespace)
}

/// Splits text into sentences on `\n`, `!`, `?`, `;`, and `.` only when `.` is a real sentence boundary.
pub(super) fn split_sentences_preserving_dots(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        let is_boundary = match ch {
            '\n' | '!' | '?' | ';' => true,
            '.' => is_sentence_dot_boundary(text, idx),
            _ => false,
        };
        if is_boundary {
            out.push(&text[start..idx]);
            start = idx + ch.len_utf8();
        }
    }
    if start <= text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Returns the active trailing clause after `\n`, `!`, `?`, `;`, `,`, or a sentence-boundary `.`.
fn trailing_clause_preserving_dots(draft: &str) -> &str {
    for (idx, ch) in draft.char_indices().rev() {
        let is_boundary = match ch {
            '\n' | '!' | '?' | ';' | ',' => true,
            '.' => is_sentence_dot_boundary(draft, idx),
            _ => false,
        };
        if is_boundary {
            return &draft[idx + ch.len_utf8()..];
        }
    }
    draft
}

/// Predictor bilingüe (ES + EN) de cláusulas y colocaciones tanto al inicio como a mitad de oración.
pub fn suggest_bilingual_continuation(
    draft: &str,
    last_ai_text: &str,
    ui_prefer_spanish: bool,
    is_non_dev_chat: bool,
) -> Option<String> {
    let trimmed = draft.trim_start();
    if trimmed.chars().count() < 2 || trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let ends_with_space = draft.ends_with(char::is_whitespace);
    // Focus on the active trailing clause after sentence/clause punctuation without splitting filenames.
    let clause = trailing_clause_preserving_dots(draft).trim_start();
    if clause.is_empty() {
        return None;
    }
    let effective_es = detect_draft_prefer_spanish(clause, last_ai_text, ui_prefer_spanish);
    // Strict language isolation: never fall back to the opposite language table.
    let tables: [&[(&str, &str)]; 2] = if is_non_dev_chat {
        if effective_es {
            [MID_CLAUSE_GENERAL_ES, MID_CLAUSE_DEV_ES]
        } else {
            [MID_CLAUSE_GENERAL_EN, MID_CLAUSE_DEV_EN]
        }
    } else if effective_es {
        [MID_CLAUSE_DEV_ES, MID_CLAUSE_GENERAL_ES]
    } else {
        [MID_CLAUSE_DEV_EN, MID_CLAUSE_GENERAL_EN]
    };
    for table in tables {
        if let Some((_, suffix)) = match_mid_clause_table(clause, ends_with_space, table)
            && !suffix.is_empty()
        {
            return Some(suffix);
        }
    }
    None
}
