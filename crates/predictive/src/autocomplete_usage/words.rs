use super::*;

#[derive(Debug, Clone)]
pub(super) struct WordSpan<'a> {
    pub(super) raw: &'a str,
    pub(super) folded: String,
    pub(super) end_byte: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WordMatch {
    Exact,
    Prefix,
    Typo,
}

pub(crate) fn clean_word_token_pub(raw: &str) -> &str {
    clean_word_token(raw)
}

pub(crate) fn is_stopword_pub(w: &str) -> bool {
    is_stopword(w)
}

pub(super) fn clean_word_token(raw: &str) -> &str {
    raw.trim_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | '¿' | '¡'
                | '(' | ')' | '[' | ']' | '{' | '}'
                | '"' | '\'' | '“' | '”' | '`' | '*'
        )
    })
}

pub(super) fn is_valid_ngram_word(w: &str) -> bool {
    let char_len = w.chars().count();
    if w.is_empty()
        || char_len > 40
        || w.starts_with("http://")
        || w.starts_with("https://")
        || !w.chars().any(char::is_alphabetic)
    {
        return false;
    }
    if char_len >= 8 && w.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    true
}

pub(super) fn extract_word_spans(text: &str) -> Vec<WordSpan<'_>> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ws_len: usize = text[i..]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        i += ws_len;
        if i >= bytes.len() {
            break;
        }
        let tok_len: usize = text[i..]
            .chars()
            .take_while(|c| !c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        let tok_start = i;
        let tok_end = i + tok_len;
        i = tok_end;

        let raw_tok = &text[tok_start..tok_end];
        let cleaned = clean_word_token(raw_tok);
        if cleaned.is_empty() {
            continue;
        }
        let offset_in_tok = cleaned.as_ptr() as usize - raw_tok.as_ptr() as usize;
        let end_byte = tok_start + offset_in_tok + cleaned.len();
        out.push(WordSpan {
            raw: cleaned,
            folded: fold_spanish(cleaned),
            end_byte,
        });
    }
    out
}

/// Damerau-Levenshtein <= 1 sin asignaciones en heap para palabras <= 48 caracteres.
fn edit_distance_le_1(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let mut abuf = ['\0'; 48];
    let mut bbuf = ['\0'; 48];
    let mut la = 0usize;
    for c in a.chars() {
        if la == abuf.len() {
            return false;
        }
        abuf[la] = c;
        la += 1;
    }
    let mut lb = 0usize;
    for c in b.chars() {
        if lb == bbuf.len() {
            return false;
        }
        bbuf[lb] = c;
        lb += 1;
    }
    if la.abs_diff(lb) > 1 {
        return false;
    }
    let ac = &abuf[..la];
    let bc = &bbuf[..lb];
    if la == lb {
        let mut i = 0;
        let mut diffs = 0;
        while i < la {
            if ac[i] != bc[i] {
                diffs += 1;
                if diffs > 1 {
                    return false;
                }
                if i + 1 < la && ac[i] == bc[i + 1] && ac[i + 1] == bc[i] {
                    i += 2;
                    continue;
                }
            }
            i += 1;
        }
        diffs <= 1
    } else {
        let (short, long) = if la < lb { (ac, bc) } else { (bc, ac) };
        let mut si = 0;
        let mut li = 0;
        let mut skipped = false;
        while si < short.len() && li < long.len() {
            if short[si] == long[li] {
                si += 1;
                li += 1;
            } else if !skipped {
                skipped = true;
                li += 1;
            } else {
                return false;
            }
        }
        true
    }
}

fn is_3char_transposition(a: &str, b: &str) -> bool {
    let mut ai = a.chars();
    let mut bi = b.chars();
    match (ai.next(), ai.next(), ai.next(), ai.next(), bi.next(), bi.next(), bi.next(), bi.next()) {
        (Some(a0), Some(a1), Some(a2), None, Some(b0), Some(b1), Some(b2), None) => {
            (a0 == b1 && a1 == b0 && a2 == b2) || (a0 == b0 && a1 == b2 && a2 == b1)
        }
        _ => false,
    }
}

pub(super) fn match_word(q: &str, cand: &str, allow_prefix: bool) -> Option<WordMatch> {
    if q == cand {
        return Some(WordMatch::Exact);
    }
    if allow_prefix && cand.starts_with(q) && cand.len() > q.len() {
        return Some(WordMatch::Prefix);
    }
    if (q.chars().count() >= 4 && cand.chars().count() >= 4 && edit_distance_le_1(q, cand))
        || is_3char_transposition(q, cand)
    {
        return Some(WordMatch::Typo);
    }
    None
}

pub(super) fn is_stopword(w: &str) -> bool {
    matches!(
        w,
        "el" | "la"
            | "los"
            | "las"
            | "un"
            | "una"
            | "unos"
            | "unas"
            | "de"
            | "del"
            | "al"
            | "a"
            | "en"
            | "y"
            | "o"
            | "que"
            | "con"
            | "por"
            | "para"
            | "es"
            | "se"
            | "lo"
            | "le"
            | "su"
            | "mi"
            | "no"
            | "si"
            | "the"
            | "an"
            | "of"
            | "to"
            | "in"
            | "on"
            | "at"
            | "for"
            | "with"
            | "and"
            | "or"
            | "is"
            | "it"
            | "this"
            | "that"
    )
}
