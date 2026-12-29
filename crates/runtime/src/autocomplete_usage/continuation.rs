use super::continuation_tables::{
    MID_CLAUSE_DEV_EN,
    MID_CLAUSE_DEV_ES,
    MID_CLAUSE_GENERAL_EN,
    MID_CLAUSE_GENERAL_ES,
};
use super::*;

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
pub(crate) fn split_sentences_preserving_dots(text: &str) -> Vec<&str> {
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
pub fn trailing_clause_preserving_dots(draft: &str) -> &str {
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
    let clause = trailing_clause_preserving_dots(draft).trim_start();
    if clause.is_empty() {
        return None;
    }
    // Detect language on the FULL draft first (not only the short trailing clause after `,`),
    // so a Spanish sentence never flips to English after a comma or shared technical term.
    let effective_es = detect_draft_prefer_spanish(trimmed, last_ai_text, ui_prefer_spanish);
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
