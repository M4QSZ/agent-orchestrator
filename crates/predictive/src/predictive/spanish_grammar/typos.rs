use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Detecta palabras con alta probabilidad de ser errores tipográficos (`mejorarrlo`, `sifue`, `hazta`,
/// `necesto`, `errror`) para no contaminar bigramas ni `bigram_display` cuando `count < 4`.
pub fn is_likely_typo(word: &str, count: u32) -> bool {
    if count >= 4 {
        return false;
    }
    let trimmed = word.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() < 4 || !chars.iter().all(|c| c.is_alphabetic()) {
        return false;
    }
    // 1. Tres letras iguales consecutivas (`errror`, `holaaa`, `siiigue`) casi nunca existen en ES/EN.
    for w in chars.windows(3) {
        if w[0].eq_ignore_ascii_case(&w[1]) && w[1].eq_ignore_ascii_case(&w[2]) {
            return true;
        }
    }
    let folded = fold_spanish(trimmed);
    // 2. Doble `rr` seguida de consonante (`mejorarrlo`) o doble `ll` seguida de consonante.
    if folded.contains("rrl") || folded.contains("rrm") || folded.contains("rrs") {
        return true;
    }
    // 3. Lista de palabras frecuentes ES + EN para detectar typos a distancia 1 sin falsos positivos.
    const KNOWN_COMMON_WORDS: &[&str] = &[
        // Español
        "hasta", "sigue", "necesito", "quiero", "puedes", "revisa", "arregla", "mejora",
        "mejorar", "mejorarlo", "cambios", "archivo", "archivos", "codigo", "sistema", "texto",
        "prediccion", "predictivo", "proyecto", "problema", "problemas", "error", "errores",
        "funciona", "funcione", "pantalla", "ventana", "memoria", "rendimiento", "velocidad",
        "precision", "actualizacion", "compila", "verifica", "ejecuta", "prueba", "pruebas",
        "tambien", "despues", "antes", "ahora", "cuando", "donde", "porque", "siempre", "nunca",
        "entonces", "todavia", "mientras", "cualquier", "siguiente", "pendiente", "terminar",
        "continuar", "explicar", "analizar", "optimizar", "refactorizar", "dispositivos",
        // Inglés
        "should", "would", "could", "please", "without", "before", "after", "between", "through",
        "because", "already", "always", "never", "instead", "another", "together", "change",
        "changes", "update", "updates", "updating", "build", "building", "check", "checking",
        "verify", "verifying", "compile", "compiling", "warning", "warnings", "function",
        "functions", "component", "components", "performance", "memory", "predict", "predictive",
        "keyboard", "terminal", "window", "windows", "screen", "branch", "branches", "commit",
        "commits", "review", "reviewing", "refactor", "refactoring", "optimize", "optimizing",
        "implement", "implementing", "explain", "search", "searching", "debug", "debugging",
        "remove", "delete", "create", "install", "config", "server", "servers", "client",
        "thread", "threads", "message", "messages", "project", "projects", "folder", "module",
        "modules", "system", "broken", "breaking", "failing", "working", "running", "testing",
        "loading", "saving", "pushing", "receive", "improvement", "improvements", "suggestion",
        "suggestions", "template", "templates", "feature", "features", "variable", "variables",
        "endpoint", "endpoints", "package", "packages", "script", "scripts", "issue", "issues",
    ];
    static KNOWN_COMMON_WORD_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    static KNOWN_COMMON_WORDS_BY_LEN: OnceLock<HashMap<usize, Vec<&'static str>>> = OnceLock::new();
    let known = KNOWN_COMMON_WORD_SET.get_or_init(|| KNOWN_COMMON_WORDS.iter().copied().collect());
    if known.contains(folded.as_str()) {
        return false;
    }
    // Si es una inflexión/palabra técnica válida conocida (ES o EN), nunca marcar como typo.
    if lookup_lexicon_morph(&folded, &trimmed.to_lowercase()).is_some()
        || is_spanish_infinitive(&folded)
        || is_common_subjunctive(&folded, &trimmed.to_lowercase())
        || is_english_base_verb(&folded)
        || is_english_third_person_verb(&folded)
        || is_english_clear_singular(&folded)
        || is_english_clear_plural(&folded)
        || is_known_english_noun_or_adj(&folded)
    {
        return false;
    }
    // Distancia de edición 1 contra palabras frecuentes (>= 5 chars) => probable typo.
    if folded.len() >= 5 {
        let by_len = KNOWN_COMMON_WORDS_BY_LEN.get_or_init(|| {
            let mut buckets: HashMap<usize, Vec<&str>> = HashMap::new();
            for &word in KNOWN_COMMON_WORDS {
                buckets.entry(word.len()).or_default().push(word);
            }
            buckets
        });
        let lengths = (folded.len() - 1).max(5)..=folded.len() + 1;
        for &target in lengths.filter_map(|len| by_len.get(&len)).flatten() {
            if is_edit_distance_one(&folded, target) {
                // Evitar falsos positivos de plural/género/conjugación regular (`cambio`/`cambios`, `nuevo`/`nueva`, `fixed`/`fixes`).
                let same_stem_plural = (folded.len() == target.len() + 1
                    && folded.starts_with(target)
                    && matches!(folded.as_bytes().last(), Some(b's' | b'd')))
                    || (target.len() == folded.len() + 1
                        && target.starts_with(&folded)
                        && matches!(target.as_bytes().last(), Some(b's' | b'd')));
                let same_stem_gender = folded.len() == target.len()
                    && folded[..folded.len() - 1] == target[..target.len() - 1]
                    && matches!(
                        (folded.as_bytes().last(), target.as_bytes().last()),
                        (Some(b'a'), Some(b'o'))
                            | (Some(b'o'), Some(b'a'))
                            | (Some(b'a'), Some(b'e'))
                            | (Some(b'e'), Some(b'a'))
                            | (Some(b's'), Some(b'd'))
                            | (Some(b'd'), Some(b's'))
                    );
                if !same_stem_plural && !same_stem_gender {
                    return true;
                }
            }
        }
    }
    false
}

fn is_edit_distance_one(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let la = ab.len();
    let lb = bb.len();
    if la.abs_diff(lb) > 1 {
        return false;
    }
    if la == lb {
        let mut diffs = [0usize; 2];
        let mut count = 0;
        for i in 0..la {
            if ab[i] != bb[i] {
                if count == diffs.len() {
                    return false;
                }
                diffs[count] = i;
                count += 1;
            }
        }
        let [i, j] = diffs;
        return count == 1
            || (count == 2 && j == i + 1 && ab[i] == bb[j] && ab[j] == bb[i]);
    }
    let (short, long) = if la < lb { (ab, bb) } else { (bb, ab) };
    let (mut i, mut j, mut skipped) = (0usize, 0usize, false);
    while i < short.len() && j < long.len() {
        if short[i] == long[j] {
            i += 1;
            j += 1;
        } else if skipped {
            return false;
        } else {
            skipped = true;
            j += 1;
        }
    }
    true
}
