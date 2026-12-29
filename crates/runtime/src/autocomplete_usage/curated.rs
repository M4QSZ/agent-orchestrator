use super::*;

/// Diccionario compacto curado de continuaciones naturales para desarrollo/Cockpit en español e inglés.
/// Prioridad más baja: solo se usa cuando `AutocompleteUsage` y el contexto del hilo no producen coincidencia.
const CURATED_DEV_PHRASES_ES: &[&str] = &[
    "revisa los cambios y corre los tests",
    "corrige el error y verifica con los tests",
    "arregla el fallo y vuelve a compilar",
    "explica cómo funciona este módulo paso a paso",
    "implementa esta funcionalidad con pruebas unitarias",
    "agrega pruebas unitarias para este cambio",
    "añade tests unitarios y verifica que pasen",
    "optimiza el rendimiento sin romper compatibilidad",
    "refactoriza este código para hacerlo más limpio",
    "resume los cambios realizados y el resultado de las pruebas",
    "busca dónde se define y usa este símbolo",
    "compila y ejecuta los tests del proyecto",
    "crea un plan paso a paso antes de editar",
    "actualiza la implementación y verifica con cargo test",
    "verifica que compila sin warnings y pasan los tests",
    "haz commit y push de los cambios",
    "muestra el diff de los cambios realizados",
    "analiza la causa raíz del problema",
    "debuggea este error y propón una solución",
    "mejora la legibilidad y cobertura de tests",
    "corre los tests y reporta el resultado",
    "comprueba que no haya regresiones",
    "necesito que mejores el rendimiento y la precisión",
    "quiero que arregles esto y subas la actualización",
    "arréglalo y súbelo a git para probar la actualización",
    "me avisas cuando esté listo",
    "sube los cambios a main y verifica el CI",
    "asegúrate de que funcione en Windows, macOS y Linux",
    "puedes revisar por qué está fallando esto",
    "haz una auditoría completa de rendimiento y bugs",
    "continúa con el siguiente paso pendiente",
    "revierte el último cambio y prueba un enfoque más simple",
];

const CURATED_DEV_PHRASES_EN: &[&str] = &[
    "fix the error and run the tests",
    "review the changes and run the tests",
    "explain how this module works step by step",
    "implement this feature with unit tests",
    "add unit tests for this change",
    "refactor this code to make it cleaner",
    "optimize performance without breaking compatibility",
    "summarize the changes made and test results",
    "search where this symbol is defined and used",
    "check that everything builds and tests pass",
    "verify with cargo test and report the output",
    "update the implementation and add unit tests",
    "create a step-by-step plan before editing",
    "run the unit tests and fix any failures",
    "build and verify there are no warnings",
    "debug this issue and identify the root cause",
    "improve readability and edge-case handling",
    "write unit tests covering the main edge cases",
    "commit and push these changes",
    "show the diff of the modified files",
    "analyze the root cause of this issue",
    "check for regressions across the workspace",
    "can you review this and suggest improvements",
    "please fix the failing tests and verify",
    "help me debug why this is failing",
    "how does this function handle edge cases",
    "what is causing this error and how do we fix it",
    "where is this symbol defined and called",
    "why does this fail under concurrent load",
    "let's make this faster and reduce memory usage",
    "clean up dead code and unused imports",
    "make sure it works on Windows, macOS, and Linux",
    "compare the performance before and after this change",
    "audit this module for bugs and security issues",
    "continue with the next pending step and verify",
    "revert the last change and try a simpler approach",
];

const CURATED_GENERAL_PHRASES_ES: &[&str] = &[
    "ayúdame a redactar un mensaje claro y breve",
    "resume este texto en 3 puntos clave",
    "explícame esto de forma sencilla paso a paso",
    "haz un plan paso a paso para organizar esto",
    "traduce esto al inglés de forma natural",
    "corrige la redacción y ortografía de este texto",
    "dame 3 opciones breves para responder",
    "compara los pros y contras de estas opciones",
];

const CURATED_GENERAL_PHRASES_EN: &[&str] = &[
    "help me write a clear and concise message",
    "summarize this text in 3 key bullet points",
    "explain this simply step by step",
    "create a step-by-step plan to organize this",
    "translate this into natural Spanish",
    "proofread and polish this text for clarity",
    "give me 3 short options to reply",
    "compare the pros and cons of these options",
    "can you make this shorter and more direct",
    "please draft a polite follow-up email",
];

fn match_curated_in_lists(trimmed: &str, trimmed_chars: usize, lists: &[&[&str]]) -> Option<String> {
    let folded_query = fold_spanish(trimmed);
    for &list in lists {
        for &phrase in list {
            let phrase_chars = phrase.chars().count();
            if phrase_chars <= trimmed_chars + 1 {
                continue;
            }
            let folded_phrase = fold_spanish(phrase);
            if folded_phrase.starts_with(&folded_query) {
                let suffix: String = phrase.chars().skip(trimmed_chars).collect();
                if !suffix.is_empty() {
                    return Some(suffix);
                }
            }
        }
    }
    const POLITE_PREFIXES: &[&str] = &[
        "please ",
        "can you ",
        "could you ",
        "por favor ",
        "puedes ",
    ];
    for &pol in POLITE_PREFIXES {
        if let Some(rest_folded) = folded_query.strip_prefix(pol) {
            let rest_chars = rest_folded.chars().count();
            if rest_chars >= 2 {
                for &list in lists {
                    for &phrase in list {
                        let phrase_chars = phrase.chars().count();
                        if phrase_chars <= rest_chars + 1 {
                            continue;
                        }
                        if fold_spanish(phrase).starts_with(rest_folded) {
                            let suffix: String = phrase.chars().skip(rest_chars).collect();
                            if !suffix.is_empty() {
                                return Some(suffix);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Devuelve una continuación curada (español o inglés) para arranque en frío (*cold start*)
/// tras 1 palabra + espacio o una palabra parcial de >= 2 caracteres, auto-detectando el idioma del borrador.
pub fn curated_fallback_suggestion(draft: &str, prefer_spanish: bool) -> Option<String> {
    let trimmed = draft.trim_start();
    let trimmed_chars = trimmed.chars().count();
    if trimmed_chars < 2 || trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let effective_es = detect_draft_prefer_spanish(trimmed, "", prefer_spanish);
    // Strict ES/EN isolation: never fall back to the opposite-language curated list.
    let lists: [&[&str]; 1] = if effective_es {
        [CURATED_DEV_PHRASES_ES]
    } else {
        [CURATED_DEV_PHRASES_EN]
    };
    match_curated_in_lists(trimmed, trimmed_chars, &lists)
}

/// Variante general (sin jerga técnica/dev) para Modo Simple y chats de asistente personal (ES + EN).
pub fn curated_general_fallback_suggestion(draft: &str, prefer_spanish: bool) -> Option<String> {
    let trimmed = draft.trim_start();
    let trimmed_chars = trimmed.chars().count();
    if trimmed_chars < 2 || trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let effective_es = detect_draft_prefer_spanish(trimmed, "", prefer_spanish);
    // Strict ES/EN isolation: never fall back to the opposite-language curated list.
    let lists: [&[&str]; 1] = if effective_es {
        [CURATED_GENERAL_PHRASES_ES]
    } else {
        [CURATED_GENERAL_PHRASES_EN]
    };
    match_curated_in_lists(trimmed, trimmed_chars, &lists)
}
