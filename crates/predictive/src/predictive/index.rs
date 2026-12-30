//! Índice inmutable por turno (`Arc<TurnPredictionIndex>`) construido una sola vez en
//! segundo plano cuando cambia el estado relevante del hilo, `diff_files`, `tools` o la terminal.
//! Evita re-escanear markdown, símbolos y vocabulario en cada pulsación de tecla.
//!
//! cockpit-size: TurnPredictionIndex snapshot schema, builders and unit tests kept together while live extraction lives in turn_extract.rs.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::autocomplete_usage::{clean_word_token_pub, fold_spanish, is_stopword_pub};

const MAX_BACKTICK_SYMBOLS: usize = 64;
const MAX_DOMAIN_WORDS: usize = 96;
const MAX_RECENT_FILES: usize = 32;
const MAX_REPLY_QUESTIONS: usize = 16;
const MAX_ENTITY_NAMES: usize = 24;
const MAX_EXTRA_TURNS: usize = 3;

const PYTHON_EXCEPTIONS: &[&str] = &[
    "TypeError",
    "NameError",
    "AttributeError",
    "ImportError",
    "KeyError",
    "ValueError",
];

/// Entrada liviana y clonable (sin referencias al hilo GPUI) para construir el índice en background.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TurnPredictionInput {
    pub last_ai_markdown: String,
    pub modified_files: Vec<String>,
    pub diff_files: Vec<String>,
    pub analyzed_files: Vec<String>,
    pub terminal_tail: String,
    pub has_error_turn: bool,
    pub prefer_spanish_ui: bool,
    pub next_plan_step: Option<String>,
    #[serde(default)]
    pub extra_ai_markdowns: Vec<String>,
    #[serde(default)]
    pub repo_names: Vec<String>,
    #[serde(default)]
    pub skill_names: Vec<String>,
    #[serde(default)]
    pub branch_names: Vec<String>,
    #[serde(default)]
    pub bridge_names: Vec<String>,
    #[serde(default)]
    pub model_names: Vec<String>,
    #[serde(default)]
    pub repo_commands: Vec<String>,
    /// Actividades de herramientas vivas (`(tool_name, summary)`) de los turnos recientes del hilo.
    #[serde(default)]
    pub tool_activities: Vec<(String, String)>,
    /// Rutas de archivos adjuntos del compositor o turnos recientes.
    #[serde(default)]
    pub attachment_paths: Vec<String>,
    /// Mensajes recientes del usuario en el hilo para extraer archivos, símbolos y términos del tema.
    #[serde(default)]
    pub recent_user_texts: Vec<String>,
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
    pub repo_names: Vec<String>,
    pub skill_names: Vec<String>,
    pub branch_names: Vec<String>,
    pub bridge_names: Vec<String>,
    pub model_names: Vec<String>,
    pub repo_commands: Vec<String>,
}

fn clamp_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut idx = byte_idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn dedup_capped(items: &[String], max_items: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_string());
            if out.len() >= max_items {
                break;
            }
        }
    }
    out
}

fn collect_backtick_tokens_into(
    markdown: &str,
    out: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    let mut in_fence = false;
    for line in markdown.lines() {
        if out.len() >= MAX_BACKTICK_SYMBOLS {
            return;
        }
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
                        return;
                    }
                }
            }
            let _ = parts.next();
        }
    }
}

fn extract_backtick_tokens_multi(primary: &str, extras: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_backtick_tokens_into(primary, &mut out, &mut seen);
    for extra in extras.iter().take(MAX_EXTRA_TURNS) {
        if out.len() >= MAX_BACKTICK_SYMBOLS {
            break;
        }
        collect_backtick_tokens_into(extra, &mut out, &mut seen);
    }
    out
}

fn accumulate_domain_words(sample: &str, counts: &mut HashMap<String, (u32, String)>, weight: u32) {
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
        entry.0 += weight;
        // Prefiere grafía con tildes/ñ si aparece en la conversación.
        if lower_display.chars().any(|c| !c.is_ascii()) {
            entry.1 = lower_display;
        }
    }
}

fn extract_domain_words_multi(
    primary_sample: &str,
    extras: &[String],
    recent_users: &[String],
) -> Vec<(String, String, u32)> {
    let mut counts: HashMap<String, (u32, String)> = HashMap::new();
    crate::predictive::turn_extract::accumulate_user_domain_words(recent_users, &mut counts);
    accumulate_domain_words(primary_sample, &mut counts, 2);
    for extra in extras.iter().take(MAX_EXTRA_TURNS) {
        if extra.is_empty() {
            continue;
        }
        let slice = if extra.len() <= 2_048 {
            extra.as_str()
        } else {
            let start = clamp_char_boundary(extra, extra.len() - 2_048);
            &extra[start..]
        };
        accumulate_domain_words(slice, &mut counts, 1);
    }
    let mut list: Vec<(String, String, u32)> = counts
        .into_iter()
        .map(|(folded, (freq, display))| (folded, display, freq))
        .collect();
    list.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.len().cmp(&b.1.len())));
    list.truncate(MAX_DOMAIN_WORDS);
    list
}

fn is_ident_boundary(bytes: &[u8], start: usize, end: usize) -> bool {
    let prev_ok =
        start == 0 || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
    let next_ok =
        end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
    prev_ok && next_ok
}

fn extract_error_code(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut best: Option<(usize, String)> = None;

    let mut consider = |pos: usize, code: String| {
        if best
            .as_ref()
            .is_none_or(|(p, c)| pos > *p || (pos == *p && code.len() > c.len()))
        {
            best = Some((pos, code));
        }
    };

    let mut i = 0usize;
    while i < bytes.len() {
        // Rust `E0425`
        if i + 5 <= bytes.len()
            && bytes[i] == b'E'
            && bytes[i + 1..i + 5].iter().all(u8::is_ascii_digit)
            && is_ident_boundary(bytes, i, i + 5)
        {
            consider(i, text[i..i + 5].to_string());
        }
        // TypeScript `TS2304` / `TS18048` and C# `CS0103`
        if i + 6 <= bytes.len()
            && ((bytes[i] == b'T' && bytes[i + 1] == b'S')
                || (bytes[i] == b'C' && bytes[i + 1] == b'S'))
            && bytes[i + 2..i + 6].iter().all(u8::is_ascii_digit)
        {
            let is_ts = bytes[i] == b'T';
            let end = if is_ts && i + 7 <= bytes.len() && bytes[i + 6].is_ascii_digit() {
                i + 7
            } else {
                i + 6
            };
            if is_ident_boundary(bytes, i, end) {
                consider(i, text[i..end].to_string());
            }
        }
        i += 1;
    }

    // Python exception names (`TypeError`, `NameError`, `AttributeError`, `ImportError`, `KeyError`, `ValueError`).
    for &exc in PYTHON_EXCEPTIONS {
        let mut search_from = 0usize;
        while let Some(rel) = text[search_from..].find(exc) {
            let pos = search_from + rel;
            let end = pos + exc.len();
            if is_ident_boundary(bytes, pos, end) {
                consider(pos, exc.to_string());
            }
            search_from = end;
        }
    }

    best.map(|(_, code)| code)
}

fn extract_error_summary(text: &str) -> Option<String> {
    for line in text.lines().rev().take(40) {
        let t = line.trim();
        let low = t.to_ascii_lowercase();
        if low.starts_with("error[e")
            || low.starts_with("error:")
            || low.contains("error ts")
            || low.contains("error cs")
            || low.contains("test result: failed")
            || low.contains("compilation failed")
            || low.contains("build failed")
            || low.contains("panicked at")
            || low.contains("traceback")
            || PYTHON_EXCEPTIONS
                .iter()
                .any(|exc| t.starts_with(exc) && t[exc.len()..].starts_with(':'))
        {
            let capped_end = clamp_char_boundary(t, 120);
            return Some(t[..capped_end].to_string());
        }
    }
    None
}

fn find_last_cmd_occurrence(low_text: &str, needle_low: &str) -> Option<usize> {
    if needle_low.is_empty() {
        return None;
    }
    let bytes = low_text.as_bytes();
    let mut search_end = low_text.len();
    while let Some(pos) = low_text[..search_end].rfind(needle_low) {
        let end = pos + needle_low.len();
        let prev_ok = pos == 0 || !(bytes[pos - 1].is_ascii_alphanumeric() || bytes[pos - 1] == b'_');
        let next_ok = end == bytes.len()
            || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_' || bytes[end] == b'-');
        if prev_ok && next_ok {
            return Some(pos);
        }
        if pos == 0 {
            break;
        }
        search_end = pos;
    }
    None
}

fn extract_last_cmd(text: &str, repo_commands: &[String]) -> Option<String> {
    const KNOWN_CMDS: &[&str] = &[
        "cargo test",
        "cargo check",
        "cargo build",
        "cargo clippy",
        "cargo run",
        "cargo fmt",
        "npm run build",
        "npm run test",
        "npm test",
        "pnpm test",
        "pnpm build",
        "yarn test",
        "bun test",
        "bun run",
        "uv run",
        "pytest",
        "docker compose",
        "gh pr",
        "rojo",
        "lune",
        "gradle",
        "xcodebuild",
        "git status",
        "git diff",
        "git push",
    ];
    let low = text.to_ascii_lowercase();
    let mut best: Option<(usize, String)> = None;

    for &cmd in KNOWN_CMDS {
        if let Some(pos) = find_last_cmd_occurrence(&low, cmd)
            && best
                .as_ref()
                .is_none_or(|(p, c)| pos > *p || (pos == *p && cmd.len() > c.len()))
        {
            best = Some((pos, cmd.to_string()));
        }
    }
    for cmd in repo_commands {
        let trimmed = cmd.trim();
        if trimmed.len() < 3 {
            continue;
        }
        let cmd_low = trimmed.to_ascii_lowercase();
        if let Some(pos) = find_last_cmd_occurrence(&low, &cmd_low)
            && best
                .as_ref()
                .is_none_or(|(p, c)| pos > *p || (pos == *p && trimmed.len() > c.len()))
        {
            best = Some((pos, trimmed.to_string()));
        }
    }
    best.map(|(_, cmd)| cmd)
}

fn is_error_like_token(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() == 5 && b[0] == b'E' && b[1..].iter().all(u8::is_ascii_digit) {
        return true;
    }
    if (b.len() == 6 || b.len() == 7)
        && b[0] == b'T'
        && b[1] == b'S'
        && b[2..].iter().all(u8::is_ascii_digit)
    {
        return true;
    }
    if b.len() == 6 && b[0] == b'C' && b[1] == b'S' && b[2..].iter().all(u8::is_ascii_digit) {
        return true;
    }
    PYTHON_EXCEPTIONS.contains(&s)
}

fn is_valid_code_symbol(s: &str) -> bool {
    if s.len() < 6 || s.contains('/') || s.contains('.') || is_error_like_token(s) {
        return false;
    }
    let has_underscore = s.contains('_');
    let has_path_sep = s.contains("::");
    let has_camel =
        s.chars().skip(1).any(char::is_uppercase) && s.chars().any(char::is_lowercase);
    has_underscore || has_path_sep || has_camel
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
        let thread_has_ai_turn = !ai_md.is_empty()
            || input.extra_ai_markdowns.iter().any(|m| !m.is_empty())
            || input.has_error_turn;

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

        // Deduplicar archivos preservando prioridad en vivo:
        // modified -> live conversation (tools/adjuntos/menciones) -> diff_files -> analyzed.
        let live_conv_files = crate::predictive::turn_extract::extract_live_conversation_files(
            &input.tool_activities,
            &input.attachment_paths,
            &input.recent_user_texts,
            ai_md,
            &input.extra_ai_markdowns,
        );
        let mut recent_files: Vec<String> = Vec::new();
        let mut seen_files: HashSet<String> = HashSet::new();
        for list in [
            &input.modified_files,
            &live_conv_files,
            &input.diff_files,
            &input.analyzed_files,
        ] {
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

        let repo_names = dedup_capped(&input.repo_names, MAX_ENTITY_NAMES);
        let skill_names = dedup_capped(&input.skill_names, MAX_ENTITY_NAMES);
        let branch_names = dedup_capped(&input.branch_names, MAX_ENTITY_NAMES);
        let bridge_names = dedup_capped(&input.bridge_names, MAX_ENTITY_NAMES);
        let model_names = dedup_capped(&input.model_names, MAX_ENTITY_NAMES);
        let repo_commands = dedup_capped(&input.repo_commands, MAX_ENTITY_NAMES);

        let mut backtick_symbols = extract_backtick_tokens_multi(ai_md, &input.extra_ai_markdowns);
        crate::predictive::turn_extract::extract_live_conversation_symbols(
            &input.tool_activities,
            &input.recent_user_texts,
            ai_md,
            &input.extra_ai_markdowns,
            &mut backtick_symbols,
        );
        let domain_words =
            extract_domain_words_multi(word_sample, &input.extra_ai_markdowns, &input.recent_user_texts);
        let reply_questions = extract_reply_questions(word_sample, prefer_spanish_reply);

        let term_err = extract_error_summary(&input.terminal_tail);
        let ai_err = extract_error_summary(word_sample);
        let last_error_summary = term_err.or(ai_err);
        let last_error_code = extract_error_code(&input.terminal_tail)
            .or_else(|| extract_error_code(word_sample));
        let has_error = input.has_error_turn || last_error_summary.is_some();

        let last_cmd = extract_last_cmd(&input.terminal_tail, &repo_commands)
            .or_else(|| crate::predictive::turn_extract::extract_last_tool_command(&input.tool_activities))
            .or_else(|| extract_last_cmd(word_sample, &repo_commands));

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
            repo_names,
            skill_names,
            branch_names,
            bridge_names,
            model_names,
            repo_commands,
        }
    }

    /// Nombre corto del archivo más relevante (`basename`) para rellenar `{FILE}`.
    pub fn primary_file_label(&self) -> Option<&str> {
        self.recent_files
            .first()
            .map(|p| p.rsplit('/').next().unwrap_or(p.as_str()))
    }

    /// Lista deduplicada de nombres cortos (`basename`) de hasta `limit` archivos recientes.
    pub fn candidate_file_labels(&self, limit: usize) -> Vec<&str> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for path in &self.recent_files {
            if out.len() >= limit {
                break;
            }
            let base = path.rsplit('/').next().unwrap_or(path.as_str());
            if !base.is_empty() && seen.insert(base.to_ascii_lowercase()) {
                out.push(base);
            }
        }
        out
    }

    /// Símbolo más relevante (`snake_case`/`camelCase`/`path::sym`, `len >= 6`, no códigos de error).
    pub fn primary_symbol(&self) -> Option<&str> {
        self.backtick_symbols
            .iter()
            .find_map(|s| is_valid_code_symbol(s).then_some(s.as_str()))
    }

    /// Hasta `limit` símbolos de código relevantes del turno actual y turnos recientes.
    pub fn candidate_symbols(&self, limit: usize) -> Vec<&str> {
        self.backtick_symbols
            .iter()
            .filter(|s| is_valid_code_symbol(s))
            .map(String::as_str)
            .take(limit)
            .collect()
    }

    /// Hasta `limit` comandos candidatos (`last_cmd` -> `repo_commands` -> fallback `cargo test` en Rust).
    pub fn candidate_commands(&self, limit: usize) -> Vec<&str> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        if let Some(cmd) = self.last_cmd.as_deref()
            && seen.insert(cmd.to_ascii_lowercase())
        {
            out.push(cmd);
        }
        for cmd in &self.repo_commands {
            if out.len() >= limit {
                break;
            }
            if seen.insert(cmd.to_ascii_lowercase()) {
                out.push(cmd.as_str());
            }
        }
        if out.is_empty()
            && self
                .primary_file_label()
                .is_some_and(|f| f.ends_with(".rs") || f.ends_with(".toml"))
        {
            out.push("cargo test");
        }
        out.truncate(limit);
        out
    }

    /// Busca la palabra de dominio más frecuente que comience por `folded_prefix` (zero-scan de markdown).
    pub fn complete_domain_word(&self, folded_prefix: &str, prefix_chars: usize) -> Option<String> {
        self.complete_domain_word_contextual(None, None, folded_prefix, prefix_chars)
    }

    /// Variante contextual que evalúa cada candidato con `bilingual_grammar_score(prev2, prev1, display)`.
    /// Descarta candidatos con score gramatical `<= -100` (p. ej. `está corr` nunca sugiere `corre`).
    pub fn complete_domain_word_contextual(
        &self,
        prev2: Option<&str>,
        prev1: Option<&str>,
        folded_prefix: &str,
        prefix_chars: usize,
    ) -> Option<String> {
        let mut best: Option<(i32, String)> = None;
        for (folded, display, freq) in &self.domain_words {
            if !folded.starts_with(folded_prefix) || display.chars().count() <= prefix_chars + 1 {
                continue;
            }
            let suffix: String = display.chars().skip(prefix_chars).collect();
            if suffix.chars().count() < 2 {
                continue;
            }
            let gram = if let Some(p1) = prev1.filter(|s| !s.is_empty()) {
                let g = crate::predictive::spanish_grammar::bilingual_grammar_score(
                    prev2, p1, display,
                );
                if g <= -90 {
                    continue;
                }
                g
            } else {
                0
            };
            let score = (*freq as i32) * 10 + gram;
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, suffix));
            }
        }
        best.map(|(_, s)| s)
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
            ..Default::default()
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

    #[test]
    fn extracts_multi_turn_symbols_multilang_errors_and_repo_commands() {
        let idx = TurnPredictionIndex::build(&TurnPredictionInput {
            last_ai_markdown: "Listo el cambio en `current_handler`.".into(),
            extra_ai_markdowns: vec![
                "En el turno previo revisamos `prior_turn_symbol` y arquitectura hexagonal.".into(),
            ],
            terminal_tail: "running bun test\nerror TS2304: Cannot find name 'Widget'".into(),
            repo_names: vec!["orchestrator-runtime".into()],
            skill_names: vec!["caveman".into()],
            branch_names: vec!["feat/predictive".into()],
            bridge_names: vec!["roblox-studio".into()],
            model_names: vec!["claude-sonnet-5-5".into()],
            repo_commands: vec!["cargo test -p orchestrator-runtime".into()],
            ..Default::default()
        });

        assert!(idx.backtick_symbols.iter().any(|s| s == "prior_turn_symbol"));
        assert_eq!(idx.complete_domain_word("hexa", 4).as_deref(), Some("gonal"));
        assert_eq!(idx.last_error_code.as_deref(), Some("TS2304"));
        assert_eq!(idx.last_cmd.as_deref(), Some("bun test"));
        assert_eq!(idx.repo_names, vec!["orchestrator-runtime"]);
        assert_eq!(idx.skill_names, vec!["caveman"]);
        assert_eq!(idx.branch_names, vec!["feat/predictive"]);
        assert_eq!(idx.bridge_names, vec!["roblox-studio"]);
        assert_eq!(idx.model_names, vec!["claude-sonnet-5-5"]);

        // C# and Python exceptions
        assert_eq!(
            extract_error_code("Assets/Player.cs(12,5): error CS0103: name does not exist").as_deref(),
            Some("CS0103")
        );
        assert_eq!(
            extract_error_code("Traceback (most recent call last):\nAttributeError: 'NoneType'").as_deref(),
            Some("AttributeError")
        );
        // Custom repo command wins over shorter built-in command at same offset
        let custom = vec!["cargo test -p orchestrator-runtime".to_string()];
        assert_eq!(
            extract_last_cmd("exec: cargo test -p orchestrator-runtime", &custom).as_deref(),
            Some("cargo test -p orchestrator-runtime")
        );
    }

    #[test]
    fn complete_domain_word_contextual_filters_ungrammatical_ai_words() {
        let idx = TurnPredictionIndex::build(&TurnPredictionInput {
            last_ai_markdown: "corre corre corre corre corre corriendo".into(),
            ..Default::default()
        });
        assert_eq!(
            idx.complete_domain_word_contextual(None, Some("está"), "corr", 4)
                .as_deref(),
            Some("iendo")
        );
        // Sin contexto previo, sigue devolviendo la más frecuente (`corre` -> `e` no alcanza >=2, so `iendo` or None).
        let idx2 = TurnPredictionIndex::build(&TurnPredictionInput {
            last_ai_markdown: "correr correr correr correr correr corriendo".into(),
            ..Default::default()
        });
        assert_eq!(
            idx2.complete_domain_word_contextual(None, Some("está"), "corr", 4)
                .as_deref(),
            Some("iendo")
        );
        assert_eq!(
            idx2.complete_domain_word_contextual(None, None, "corr", 4)
                .as_deref(),
            Some("er")
        );
        // Bypass -90 (`it compile` vs `it compiles`) cerrado.
        let idx3 = TurnPredictionIndex::build(&TurnPredictionInput {
            last_ai_markdown: "compile compile compile compile compile compiles".into(),
            ..Default::default()
        });
        assert_eq!(
            idx3.complete_domain_word_contextual(None, Some("it"), "comp", 4)
                .as_deref(),
            Some("iles")
        );
    }

    #[test]
    fn extracts_live_files_symbols_and_commands_from_tools_fences_and_attachments() {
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

        assert!(
            idx.recent_files.iter().any(|f| f.ends_with("lang_guard.rs")),
            "expected tool-touched file in recent_files, got {:?}",
            idx.recent_files
        );
        assert!(
            idx.recent_files.iter().any(|f| f.ends_with("design_spec.md")),
            "expected attachment in recent_files, got {:?}",
            idx.recent_files
        );
        assert!(
            idx.recent_files.iter().any(|f| f.ends_with("pipeline.rs")),
            "expected user-mentioned file in recent_files, got {:?}",
            idx.recent_files
        );
        assert!(
            idx.backtick_symbols.iter().any(|s| s == "compute_live_signal"),
            "expected fenced code fn in symbols, got {:?}",
            idx.backtick_symbols
        );
        assert!(
            idx.backtick_symbols.iter().any(|s| s == "custom_live_handler"),
            "expected user-mentioned symbol in symbols, got {:?}",
            idx.backtick_symbols
        );
        assert!(
            idx.last_cmd.as_deref().is_some_and(|c| c.starts_with("cargo test")),
            "expected live tool command, got {:?}",
            idx.last_cmd
        );
    }
}
