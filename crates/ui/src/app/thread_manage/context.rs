use super::*;

pub(super) struct ContextualAutocompleteInput<'a> {
    pub(super) trimmed: &'a str,
    pub(super) prefer_spanish: bool,
    pub(super) has_ai_turn: bool,
    pub(super) last_ai_markdown: &'a str,
    pub(super) has_error: bool,
    pub(super) next_plan_step: Option<&'a str>,
    pub(super) modified_files: &'a [String],
    pub(super) analyzed_files: &'a [String],
    pub(super) project_label: Option<&'a str>,
    pub(super) prior_user_folded: &'a HashSet<String>,
}

pub(super) fn first_unfinished_plan_step(plan: &orchestrator_core::TaskPlan) -> Option<String> {
    fn walk(nodes: &[orchestrator_core::TaskNode]) -> Option<String> {
        for node in nodes {
            if !node.children.is_empty()
                && let Some(child) = walk(&node.children)
            {
                return Some(child);
            }
            if node.status != orchestrator_core::TaskStatus::Completed {
                let title = node.title.trim();
                if !title.is_empty() {
                    return Some(title.chars().take(64).collect());
                }
            }
        }
        None
    }
    walk(&plan.tasks)
}

pub(super) fn extract_backtick_tokens(markdown: &str) -> Vec<String> {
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
                    if out.len() >= 32 {
                        return out;
                    }
                }
            }
            let _ = parts.next();
        }
    }
    out
}

fn clean_md_inline(raw: &str) -> String {
    let mut s = raw
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string();
    // Strip markdown links [label](url) -> label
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

pub(super) fn extract_reply_questions_and_options(markdown: &str, es_bonus: i32, en_bonus: i32) -> Vec<(i32, String)> {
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
            let low = orchestrator_runtime::autocomplete_usage::fold_spanish(line);
            // Direct Spanish action offers: "¿Quieres que <X>?" -> "sí, quiero que <X>"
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
                        // If the question contains an " o " choice, suggest each choice too!
                        if let Some((a, b)) = cleaned.split_once(" o ") {
                            let ca = truncate_clause(a, 44);
                            let cb = truncate_clause(b, 44);
                            if ca.chars().count() >= 3 && cb.chars().count() >= 3 {
                                out.push((270 + es_bonus, format!("prefiero {ca}")));
                                out.push((268 + es_bonus, format!("prefiero {cb}")));
                                out.push((266 + es_bonus, format!("sí, {cb}")));
                                out.push((264 + es_bonus, format!("sí, {ca}")));
                            }
                        }
                        out.push((272 + es_bonus, format!("{reply_prefix}{cleaned}")));
                    }
                }
            }
            // Direct English action offers: "Would you like me to <X>?" -> "yes, please <X>"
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
        // Extract numbered options (e.g. "1. ..." / "2. ...") near the end of the reply.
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
        out.push((258 + es_bonus, "vamos con la opción 1".into()));
        out.push((256 + es_bonus, "vamos con la opción 2".into()));
        out.push((255 + es_bonus, "aplica ambas opciones".into()));
        out.push((262 + en_bonus, format!("option 1: {o1}")));
        out.push((260 + en_bonus, format!("option 2: {o2}")));
        out.push((258 + en_bonus, "go with option 1".into()));
        out.push((256 + en_bonus, "go with option 2".into()));
        out.push((255 + en_bonus, "apply both options".into()));
    }

    if has_question {
        out.push((252 + es_bonus, "sí, hazlo por favor".into()));
        out.push((250 + es_bonus, "sí, adelante y verifica".into()));
        out.push((248 + es_bonus, "no, mejor ".into()));
        out.push((252 + en_bonus, "yes, go ahead".into()));
        out.push((250 + en_bonus, "yes, apply it and verify".into()));
        out.push((248 + en_bonus, "no, instead ".into()));
    }

    out
}
