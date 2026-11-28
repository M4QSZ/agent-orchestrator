//! Plegado de plantillas de log estilo Drain-lite (3 niveles: longitud -> primer token -> clusters).

use std::collections::HashMap;

/// Agrupa líneas de log repetitivas que solo difieren en timestamps, números, hex/UUID o
/// valores `key=<num>` en plantillas `<*>` con `(xN, first=..., last=...)`, preservando
/// errores, panics, diffs y grupos menores a 3 apariciones.
pub fn fold_log_templates(input: &str) -> String {
    let lines: Vec<&str> = input.lines().collect();
    if lines.len() < 8 {
        return input.to_string();
    }

    struct Cluster {
        template: Vec<String>,
        count: usize,
        first_idx: usize,
        first_line: String,
        last_line: String,
        raw_indices: Vec<usize>,
    }

    let mut clusters: Vec<Cluster> = Vec::new();
    let mut index: HashMap<(usize, String), Vec<usize>> = HashMap::new();
    let mut line_cluster: Vec<Option<usize>> = vec![None; lines.len()];

    for (idx, &line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || is_protected_log_line(trimmed) {
            continue;
        }
        let tokens: Vec<String> = trimmed
            .split_whitespace()
            .map(normalize_drain_token)
            .collect();
        if tokens.len() < 3 || tokens.len() > 36 {
            continue;
        }
        let key = (tokens.len(), tokens[0].clone());
        let bucket = index.entry(key).or_default();

        let mut best_cid: Option<usize> = None;
        let mut best_sim = 0usize;
        for &cid in bucket.iter() {
            let tmpl = &clusters[cid].template;
            let matches = tmpl
                .iter()
                .zip(tokens.iter())
                .filter(|(a, b)| *a == *b || a.as_str() == "<*>")
                .count();
            if matches * 100 >= tokens.len() * 60 && matches > best_sim {
                best_sim = matches;
                best_cid = Some(cid);
            }
        }

        if let Some(cid) = best_cid {
            let c = &mut clusters[cid];
            for (slot, tok) in c.template.iter_mut().zip(tokens.iter()) {
                if slot != tok {
                    *slot = "<*>".to_string();
                }
            }
            c.count += 1;
            c.last_line = trimmed.to_string();
            c.raw_indices.push(idx);
            line_cluster[idx] = Some(cid);
        } else if bucket.len() < 16 {
            let cid = clusters.len();
            clusters.push(Cluster {
                template: tokens,
                count: 1,
                first_idx: idx,
                first_line: trimmed.to_string(),
                last_line: trimmed.to_string(),
                raw_indices: vec![idx],
            });
            bucket.push(cid);
            line_cluster[idx] = Some(cid);
        }
    }

    if !clusters.iter().any(|c| c.count >= 3) {
        return input.to_string();
    }

    let mut out = Vec::with_capacity(lines.len());
    for (idx, &line) in lines.iter().enumerate() {
        match line_cluster[idx] {
            Some(cid) if clusters[cid].count >= 3 => {
                let c = &clusters[cid];
                if idx == c.first_idx {
                    let tmpl = c.template.join(" ");
                    let first_short = truncate_inline(&c.first_line, 72);
                    let last_short = truncate_inline(&c.last_line, 72);
                    out.push(format!(
                        "{tmpl} (x{}, first=`{first_short}`, last=`{last_short}`)",
                        c.count
                    ));
                }
            }
            _ => out.push(line.to_string()),
        }
    }
    out.join("\n")
}

fn is_protected_log_line(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("error")
        || lower.starts_with("fatal")
        || lower.starts_with("panic")
        || lower.contains("panicked at")
        || lower.contains("failed")
        || lower.starts_with("test result:")
        || lower.starts_with("failures:")
        || trimmed.starts_with("diff --git ")
        || trimmed.starts_with("@@ ")
        || trimmed.starts_with("+++ ")
        || trimmed.starts_with("--- ")
        || trimmed.starts_with("--> ")
        || trimmed.starts_with("... (x")
        || trimmed.starts_with("[...")
}

fn normalize_drain_token(tok: &str) -> String {
    let stripped = tok.trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | ',' | ';'));
    if stripped.is_empty() {
        return tok.to_string();
    }
    if let Some((k, v)) = stripped.split_once('=')
        && !k.is_empty()
        && !v.is_empty()
        && is_variable_atom(v)
    {
        return format!("{k}=<*>");
    }
    if is_variable_atom(stripped) {
        "<*>".to_string()
    } else {
        tok.to_string()
    }
}

fn is_variable_atom(s: &str) -> bool {
    let bytes = s.as_bytes();
    let has_digit = bytes.iter().any(|b| b.is_ascii_digit());
    if !has_digit {
        return false;
    }
    if s.chars().all(|c| {
        c.is_ascii_digit()
            || matches!(
                c,
                '.' | '-' | ':' | '/' | 'T' | 'Z' | '+' | '#' | '%' | ','
            )
    }) {
        return true;
    }
    if bytes[0].is_ascii_digit() && s.len() <= 14 {
        let digit_prefix = s
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .count();
        let suffix = &s[digit_prefix..];
        if matches!(
            suffix,
            "ns" | "us" | "µs" | "ms" | "s" | "m" | "h" | "B" | "KB" | "MB" | "GB" | "KiB" | "MiB"
        ) {
            return true;
        }
    }
    if s.len() >= 8
        && s.trim_start_matches("0x")
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == '-')
    {
        return true;
    }
    false
}

fn truncate_inline(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}
