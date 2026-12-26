//! Índice inmutable por turno (`Arc<TurnPredictionIndex>`) construido una sola vez en
//! segundo plano cuando cambia el estado relevante del hilo, `diff_files` o la terminal.
//! Evita re-escanear markdown, símbolos y vocabulario en cada pulsación de tecla.

use std::collections::{HashMap, HashSet};

use crate::autocomplete_usage::{clean_word_token_pub, fold_spanish, is_stopword_pub};

const MAX_BACKTICK_SYMBOLS: usize = 32;
const MAX_DOMAIN_WORDS: usize = 96;
const MAX_RECENT_FILES: usize = 24;
const MAX_REPLY_QUESTIONS: usize = 16;

/// Entrada liviana y clonable (sin referencias al hilo GPUI) para construir el índice en background.
#[derive(Debug, Clone, Default)]
pub struct TurnPredictionInput {
    pub last_ai_markdown: String,
    pub modified_files: Vec<String>,
    pub diff_files: Vec<String>,
    pub analyzed_files: Vec<String>,
    pub terminal_tail: String,
    pub has_error_turn: bool,
    pub prefer_spanish_ui: bool,
    pub next_plan_step: Option<String>,
}

/// Snapshot inmutable pre-calculado por turno para lookups O(1)/O(len) en Stage 0.
#[derive(Debug, Clone, Default)]
pub struct TurnPredictionIndex {
    pub backtick_symbols: Vec<String>,
    /// `(folded_word, display_with_accents, freq)` ordenado de mayor a menor frecuencia.
    pub domain_words: Vec<(String, String, u32)>,
    /// Archivos ordenados por prioridad: `modified_files` -> `diff_files` -> `analyzed_files`.
    pub recent_files: Vec<String>,
    /// Error detectado (turno de error, build/test fail en respuesta o tail de terminal).
    pub last_error_code: Option<String>,
    pub last_error_summary: Option<String>,
    /// Último comando técnico detectado en el tail de terminal o respuesta.
    pub last_cmd: Option<String>,
    /// Preguntas/ofertas pre-extraídas del final de la última respuesta IA `(score_base, reply)`.
    pub reply_questions: Vec<(i32, String)>,
    pub has_error: bool,
    pub prefer_spanish_reply: bool,
    pub next_plan_step: Option<String>,
    pub thread_has_ai_turn: bool,
}

fn clamp_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut idx = byte_idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn extract_backtick_tokens(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut parts = line.split('`');
        let _ = parts.next();
        while let Some(code) = parts.next() {
            let tok = code.trim();
            let char_len = tok.chars().count();
            if (4..=48).contains(&char_len)
                && !tok.chars().any(char::is_whitespace)
                && tok.chars().all(|c| {
                    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '#')
                })
            {
                let low = tok.to_ascii_lowercase();
                if !matches!(
                    low.as_str(),
                    "true" | "false" | "none" | "null" | "some" | "self" | "this" | "todo"
                ) && seen.insert(low)
                {
                    out.push(tok.to_string());
                    if out.len() >= MAX_BACKTICK_SYMBOLS {
                        return out;
                    }
                }
            }
            let _ = parts.next();
        }
    }
    out
}

fn extract_domain_words(sample: &str) -> Vec<(String, String, u32)> {
    let mut counts: HashMap<String, (u32, String)> = HashMap::new();
    for tok in sample.split_whitespace() {
        let w = clean_word_token_pub(tok);
        let w_chars = w.chars().count();
        if w_chars < 4 || w_chars > 28 || !w.chars().all(char::is_alphabetic) {
            continue;
        }
        let fw = fold_spanish(w);
        if is_stopword_pub(&fw) {
            continue;
        }
        let lower_display = w.to_lowercase();
        let entry = counts
            .entry(fw)
            .or_insert_with(|| (0, lower_display.clone()));
        entry.0 += 1;
        // Prefiere grafía con tildes/ñ si aparece en la conversación.
        if lower_display.chars().any(|c| !c.is_ascii()) {
            entry.1 = lower_display;
        }
    }
    let mut list: Vec<(String, String, u32)> = counts
        .into_iter()
        .map(|(folded, (freq, display))| (folded, display, freq))
        .collect();
    list.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.len().cmp(&b.1.len())));
    list.truncate(MAX_DOMAIN_WORDS);
    list
}

fn extract_error_code(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut last: Option<String> = None;
    let mut i = 0usize;
    while i + 5 <= bytes.len() {
        if bytes[i] == b'E'
            && bytes[i + 1].is_ascii_digit()
            && bytes[i + 2].is_ascii_digit()
            && bytes[i + 3].is_ascii_digit()
            && bytes[i + 4].is_ascii_digit()
        {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let next_ok = i + 5 == bytes.len() || !bytes[i + 5].is_ascii_alphanumeric();
            if prev_ok && next_ok {
                last = Some(text[i..i + 5].to_string());
            }
        }
        i += 1;
    }
    last
}

fn extract_error_summary(text: &str) -> Option<String> {
    for line in text.lines().rev().take(40) {
        let t = line.trim();
        let low = t.to_ascii_lowercase();
        if low.starts_with("error[e")
            || low.starts_with("error:")
            || low.contains("test result: failed")
            || low.contains("compilation failed")
            || low.contains("build failed")
            || low.contains("panicked at")
            || low.contains("traceback")
        {
            let capped_end = clamp_char_boundary(t, 120);
            return Some(t[..capped_end].to_string());
        }
    }
    None
}

fn extract_last_cmd(text: &str) -> Option<String> {
    const KNOWN_CMDS: &[&str] = &[
        "cargo test",
        "cargo check",
        "cargo build",
        "cargo clippy",
        "npm run build",
        "npm run test",
        "npm test",
        "pnpm test",
        "pytest",
        "git status",
        "git diff",
        "git push",
    ];
    let low = text.to_ascii_lowercase();
    let mut best: Option<(usize, &'static str)> = None;
    for &cmd in KNOWN_CMDS {
        if let Some(pos) = low.rfind(cmd)
            && best.as_ref().is_none_or(|(p, _)| pos > *p)
        {
            best = Some((pos, cmd));
        }
    }
    best.map(|(_, cmd)| cmd.to_string())
}

fn clean_md_inline(raw: &str) -> String {
    let mut s = raw
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string();
    while let Some(open) = s.find('[') {
        let Some(mid) = s[open..].find("](").map(|i| open + i) else {
            break;
        };
        let Some(close) = s[mid + 2..].find(')').map(|i| mid + 2 + i) else {
            break;
        };
        let label = s[open + 1..mid].to_string();
        s.replace_range(open..=close, &label);
    }
    s.trim_matches(|c: char| matches!(c, '?' | '¿' | '.' | ':' | ' ' | '\t' | '-' | '•' | '*'))
        .trim()
        .to_string()
}

fn truncate_clause(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    if let Some(sp) = prefix.rfind(' ')
        && sp >= max_chars / 2
    {
        return prefix[..sp].trim_end().to_string();
    }
    prefix.trim_end().to_string()
}

fn extract_reply_questions(markdown: &str, prefer_spanish: bool) -> Vec<(i32, String)> {
    let es_bonus: i32 = if prefer_spanish { 12 } else { 0 };
    let en_bonus: i32 = if !prefer_spanish { 12 } else { 0 };
    let mut out: Vec<(i32, String)> = Vec::new();
    let tail_lines: Vec<&str> = markdown
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .rev()
        .take(14)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if tail_lines.is_empty() {
        return out;
    }

    let mut has_question = false;
    let mut numbered_opts: Vec<String> = Vec::new();
    for line in &tail_lines {
        if line.contains('?') {
            has_question = true;
            let low = fold_spanish(line);
            for (needle, reply_prefix) in [
                ("¿quieres que ", "sí, quiero que "),
                ("quieres que ", "sí, quiero que "),
                ("¿te gustaria que ", "sí, me gustaría que "),
                ("te gustaria que ", "sí, me gustaría que "),
                ("¿aplicamos ", "sí, aplica "),
                ("aplicamos ", "sí, aplica "),
                ("¿hacemos ", "sí, haz "),
                ("¿lo subo ", "sí, súbelo "),
                ("¿lo aplico ", "sí, aplícalo "),
            ] {
                if let Some(pos) = low.find(needle) {
                    let start_chars = low[..pos].chars().count() + needle.chars().count();
                    let rest: String = line.chars().skip(start_chars).collect();
                    let before_q = rest.split('?').next().unwrap_or(&rest);
                    let cleaned = truncate_clause(&clean_md_inline(before_q), 62);
                    if cleaned.chars().count() >= 4 {
                        if let Some((a, b)) = cleaned.split_once(" o ") {
                            let ca = truncate_clause(a, 44);
                            let cb = truncate_clause(b, 44);
                            if ca.chars().count() >= 3 && cb.chars().count() >= 3 {
                                out.push((270 + es_bonus, format!("prefiero {ca}")));
                                out.push((268 + es_bonus, format!("prefiero {cb}")));
                            }
                        }
                        out.push((272 + es_bonus, format!("{reply_prefix}{cleaned}")));
                    }
                }
            }
            for needle in [
                "would you like me to ",
                "do you want me to ",
                "should i ",
                "want me to ",
            ] {
                if let Some(pos) = low.find(needle) {
                    let start_chars = low[..pos].chars().count() + needle.chars().count();
                    let rest: String = line.chars().skip(start_chars).collect();
                    let before_q = rest.split('?').next().unwrap_or(&rest);
                    let cleaned = truncate_clause(&clean_md_inline(before_q), 62);
                    if cleaned.chars().count() >= 4 {
                        if let Some((a, b)) = cleaned.split_once(" or ") {
                            let ca = truncate_clause(a, 44);
                            let cb = truncate_clause(b, 44);
                            if ca.chars().count() >= 3 && cb.chars().count() >= 3 {
                                out.push((270 + en_bonus, format!("i prefer {ca}")));
                                out.push((268 + en_bonus, format!("i prefer {cb}")));
                            }
                        }
                        out.push((272 + en_bonus, format!("yes, please {cleaned}")));
                    }
                }
            }
        }
        let stripped = line.trim_start_matches(|c: char| c.is_ascii_digit());
        if stripped.len() < line.len()
            && (stripped.starts_with(". ") || stripped.starts_with(") "))
        {
            let opt = truncate_clause(&clean_md_inline(&stripped[2..]), 48);
            if opt.chars().count() >= 4 {
                numbered_opts.push(opt);
            }
        }
    }

    if numbered_opts.len() >= 2 && has_question {
        let o1 = &numbered_opts[0];
        let o2 = &numbered_opts[1];
        out.push((262 + es_bonus, format!("opción 1: {o1}")));
        out.push((260 + es_bonus, format!("opción 2: {o2}")));
        out.push((262 + en_bonus, format!("option 1: {o1}")));
        out.push((260 + en_bonus, format!("option 2: {o2}")));
    }
    out.truncate(MAX_REPLY_QUESTIONS);
    out
}

impl TurnPredictionIndex {
    /// Construye un índice inmutable en un solo pase (apto para ejecutar en thread background).
    pub fn build(input: &TurnPredictionInput) -> Self {
        let ai_md = input.last_ai_markdown.as_str();
        let thread_has_ai_turn = !ai_md.is_empty() || input.has_error_turn;

        // Ventana acotada (últimos 6 KB para vocabulario y tail).
        let word_sample = if ai_md.len() <= 6_144 {
            ai_md
        } else {
            let start = clamp_char_boundary(ai_md, ai_md.len() - 6_144);
            &ai_md[start..]
        };

        let prefer_spanish_reply =
            crate::autocomplete_usage::detect_draft_prefer_spanish(
                "",
                word_sample,
                input.prefer_spanish_ui,
            );

        // Deduplicar archivos preservando prioridad: modified -> diff_files -> analyzed.
        let mut recent_files: Vec<String> = Vec::new();
        let mut seen_files: HashSet<String> = HashSet::new();
        for list in [&input.modified_files, &input.diff_files, &input.analyzed_files] {
            for raw in list {
                let norm = raw.trim().replace('\\', "/");
                if norm.is_empty() {
                    continue;
                }
                let key = norm.to_ascii_lowercase();
                if seen_files.insert(key) {
                    recent_files.push(norm);
                    if recent_files.len() >= MAX_RECENT_FILES {
                        break;
                    }
                }
            }
            if recent_files.len() >= MAX_RECENT_FILES {
                break;
            }
        }

        let backtick_symbols = extract_backtick_tokens(ai_md);
        let domain_words = extract_domain_words(word_sample);
        let reply_questions = extract_reply_questions(word_sample, prefer_spanish_reply);

        let term_err = extract_error_summary(&input.terminal_tail);
        let ai_err = extract_error_summary(word_sample);
        let last_error_summary = term_err.or(ai_err);
        let last_error_code = extract_error_code(&input.terminal_tail)
            .or_else(|| extract_error_code(word_sample));
        let has_error = input.has_error_turn || last_error_summary.is_some();

        let last_cmd = extract_last_cmd(&input.terminal_tail)
            .or_else(|| extract_last_cmd(word_sample));

        Self {
            backtick_symbols,
            domain_words,
            recent_files,
            last_error_code,
            last_error_summary,
            last_cmd,
            reply_questions,
            has_error,
            prefer_spanish_reply,
            next_plan_step: input.next_plan_step.clone(),
            thread_has_ai_turn,
        }
    }

    /// Nombre corto del archivo más relevante (`basename`) para rellenar `{FILE}`.
    pub fn primary_file_label(&self) -> Option<&str> {
        self.recent_files
            .first()
            .map(|p| p.rsplit('/').next().unwrap_or(p.as_str()))
    }

    /// Símbolo más relevante (`snake_case`/`camelCase`/`path::sym`, `len >= 6`, no códigos `E0425`).
    pub fn primary_symbol(&self) -> Option<&str> {
        self.backtick_symbols.iter().find_map(|s| {
            if s.len() < 6 || s.contains('/') || s.contains('.') {
                return None;
            }
            let b = s.as_bytes();
            let is_err_code =
                b.len() == 5 && b[0] == b'E' && b[1..].iter().all(u8::is_ascii_digit);
            if is_err_code {
                return None;
            }
            let has_underscore = s.contains('_');
            let has_path_sep = s.contains("::");
            let has_camel =
                s.chars().skip(1).any(char::is_uppercase) && s.chars().any(char::is_lowercase);
            (has_underscore || has_path_sep || has_camel).then_some(s.as_str())
        })
    }

    /// Busca la palabra de dominio más frecuente que comience por `folded_prefix` (zero-scan de markdown).
    pub fn complete_domain_word(&self, folded_prefix: &str, prefix_chars: usize) -> Option<String> {
        for (folded, display, _) in &self.domain_words {
            if folded.starts_with(folded_prefix) && display.chars().count() > prefix_chars + 1 {
                let suffix: String = display.chars().skip(prefix_chars).collect();
                if suffix.chars().count() >= 2 {
                    return Some(suffix);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_index_with_priority_files_error_cmd_and_domain_words() {
        let input = TurnPredictionInput {
            last_ai_markdown: "Revisé `render_composer_card` y optimicé la telemetría y la predicción.\n¿Quieres que aplique los cambios?".into(),
            modified_files: vec!["crates\\ui\\src\\app\\composer.rs".into()],
            diff_files: vec![
                "crates/ui/src/app/composer.rs".into(),
                "crates/ui/src/app/state.rs".into(),
            ],
            analyzed_files: vec!["crates/runtime/src/autocomplete_usage.rs".into()],
            terminal_tail: "running: cargo test\nerror[E0425]: cannot find value `foo`".into(),
            has_error_turn: false,
            prefer_spanish_ui: true,
            next_plan_step: Some("Ejecutar pruebas".into()),
        };

        let idx = TurnPredictionIndex::build(&input);
        assert_eq!(idx.recent_files.len(), 3);
        assert_eq!(idx.primary_file_label(), Some("composer.rs"));
        assert_eq!(idx.primary_symbol(), Some("render_composer_card"));
        assert_eq!(idx.last_error_code.as_deref(), Some("E0425"));
        assert_eq!(idx.last_cmd.as_deref(), Some("cargo test"));
        assert!(idx.has_error);
        assert_eq!(idx.complete_domain_word("tele", 4).as_deref(), Some("metría"));
        assert!(!idx.reply_questions.is_empty());
    }
}
