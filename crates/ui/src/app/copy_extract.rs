//! Extractor de fragmentos copiables (bloques de código, prompts y secciones Markdown).

use super::*;

pub(in crate::app) fn clean_heading_title(raw: &str) -> String {
    let mut s = raw.trim().trim_start_matches('#').trim().trim_end_matches(':').trim();
    if let Some(inner) = s.strip_prefix("**").and_then(|v| v.strip_suffix("**")) {
        s = inner.trim().trim_end_matches(':').trim();
    } else if let Some(inner) = s.strip_prefix('*').and_then(|v| v.strip_suffix('*')) {
        s = inner.trim().trim_end_matches(':').trim();
    }
    s.to_string()
}

pub(in crate::app) fn is_md_heading(line: &str) -> bool {
    let trimmed = line.trim();
    let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
    (1..=4).contains(&hashes)
        && trimmed[hashes..].starts_with(char::is_whitespace)
        && !clean_heading_title(trimmed).is_empty()
}

pub(in crate::app) fn looks_like_fence_title(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_md_heading(trimmed) {
        let title = clean_heading_title(trimmed);
        return (!title.is_empty()).then_some(title);
    }
    if trimmed.starts_with("**") && (trimmed.ends_with("**") || trimmed.ends_with("**:") || trimmed.ends_with(":**")) {
        let title = clean_heading_title(trimmed);
        return (!title.is_empty()).then_some(title);
    }
    if trimmed.ends_with(':')
        && trimmed.chars().count() <= 80
        && !trimmed.starts_with(['-', '*', '>'])
    {
        let title = clean_heading_title(trimmed);
        return (!title.is_empty()).then_some(title);
    }
    None
}

pub(in crate::app) fn fence_open_marker(trimmed_start: &str) -> Option<(String, Option<String>)> {
    let fence = ["```", "~~~"].into_iter().find(|f| trimmed_start.starts_with(f))?;
    let ch = fence.chars().next()?;
    let marker: String = trimmed_start.chars().take_while(|c| *c == ch).collect();
    let lang = trimmed_start[marker.len()..].trim();
    Some((marker, (!lang.is_empty()).then(|| lang.to_string())))
}

pub(in crate::app) fn fence_closes(trimmed_start: &str, marker: &str) -> bool {
    trimmed_start.trim_end() == marker
        || (trimmed_start.starts_with(marker) && trimmed_start[marker.len()..].trim().is_empty())
}

pub(in crate::app) fn is_single_fenced_block(body: &str) -> bool {
    if fenced_blocks(body).is_empty() {
        return false;
    }
    let mut lines = body.lines().skip_while(|l| l.trim().is_empty());
    let Some(first) = lines.next() else {
        return false;
    };
    let Some((marker, _)) = fence_open_marker(first.trim_start()) else {
        return false;
    };
    let mut closed = false;
    for line in lines {
        if !closed {
            if fence_closes(line.trim_start(), &marker) {
                closed = true;
            }
        } else if !line.trim().is_empty() {
            return false;
        }
    }
    true
}

pub(in crate::app) fn format_prompt_label(raw_title: &str, fallback_ix: Option<usize>) -> String {
    let title = raw_title.trim();
    if title.eq_ignore_ascii_case("prompt") || title.is_empty() {
        match fallback_ix {
            Some(ix) => format!("Prompt {ix}"),
            None => "Prompt".to_string(),
        }
    } else {
        format!("Prompt · {}", clip_chars(title, 22))
    }
}

pub(in crate::app) fn extract_labeled_paragraph(para: &str, inside_heading: bool) -> Option<(String, String)> {
    let lines: Vec<&str> = para.lines().collect();
    let first = lines.first()?.trim();
    let rest_body = lines[1..].join("\n");
    let rest_trimmed = rest_body.trim();

    if let Some(after_open) = first.strip_prefix("**")
        && let Some(end_bold) = after_open.find("**")
    {
        let bold_inner = after_open[..end_bold].trim();
        let after_bold = after_open[end_bold + 2..].trim();
        if bold_inner.ends_with(':') || after_bold.is_empty() || after_bold.starts_with(':') {
            let raw_label = bold_inner.trim_end_matches(':').trim();
            if raw_label.is_empty() || raw_label.chars().count() > 60 {
                return None;
            }
            let inline_body = after_bold.strip_prefix(':').unwrap_or(after_bold).trim();
            let body = match (inline_body.is_empty(), rest_trimmed.is_empty()) {
                (false, false) => format!("{inline_body}\n{rest_trimmed}"),
                (false, true) => inline_body.to_string(),
                (true, false) => rest_trimmed.to_string(),
                (true, true) => return None,
            };
            if raw_label.to_ascii_lowercase().contains("prompt") {
                return Some((format_prompt_label(raw_label, None), body));
            }
            if !inside_heading {
                return Some((clip_chars(raw_label, 26), para.trim().to_string()));
            }
        }
        return None;
    }

    if let Some((prefix, inline_body)) = first.split_once(':')
        && prefix.chars().count() <= 36
        && prefix.to_ascii_lowercase().contains("prompt")
    {
        let inline_body = inline_body.trim();
        let body = match (inline_body.is_empty(), rest_trimmed.is_empty()) {
            (false, false) => format!("{inline_body}\n{rest_trimmed}"),
            (false, true) => inline_body.to_string(),
            (true, false) => rest_trimmed.to_string(),
            (true, true) => return None,
        };
        return Some((format_prompt_label(prefix, None), body));
    }

    None
}

/// Extracts granular copyable parts (fenced blocks/prompts, heading sections, blockquotes,
/// labeled prompt paragraphs, or distinct multi-paragraph blocks) from markdown or user text.
pub(in crate::app) fn extract_copy_parts(markdown: &str) -> Vec<CopyPart> {
    let mut raw_parts: Vec<(String, String)> = Vec::new();

    // (a) Fenced blocks, enriched with any immediately preceding heading/label title.
    let mut open_fence: Option<(String, Option<String>, Option<String>, Vec<&str>)> = None;
    let mut pending_title: Option<String> = None;
    let mut fence_ix = 0usize;
    for line in markdown.lines() {
        let trimmed_start = line.trim_start();
        if let Some((marker, lang, title, lines)) = &mut open_fence {
            if fence_closes(trimmed_start, marker) {
                let code = lines.join("\n");
                if !code.trim().is_empty() {
                    fence_ix += 1;
                    let is_prompt_lang = lang.as_deref().is_some_and(|l| {
                        matches!(
                            l.to_ascii_lowercase().as_str(),
                            "text" | "txt" | "prompt" | "md" | "markdown"
                        )
                    });
                    let has_prompt_title = title
                        .as_deref()
                        .is_some_and(|t| t.to_ascii_lowercase().contains("prompt"));
                    let label = if has_prompt_title {
                        format_prompt_label(title.as_deref().unwrap_or(""), Some(fence_ix))
                    } else if is_prompt_lang {
                        match title.as_deref() {
                            Some(t) if !t.is_empty() => clip_chars(t, 26),
                            _ => format!("Prompt {fence_ix}"),
                        }
                    } else if let Some(l) = lang.as_deref().filter(|l| !l.is_empty()) {
                        format!("{fence_ix} · {l}")
                    } else {
                        format!("Bloque {fence_ix}")
                    };
                    raw_parts.push((label, code));
                }
                open_fence = None;
            } else {
                lines.push(line);
            }
        } else if let Some((marker, lang)) = fence_open_marker(trimmed_start) {
            open_fence = Some((marker, lang, pending_title.take(), Vec::new()));
        } else if line.trim().is_empty() {
            // Preserve pending title across blank lines before the block.
        } else if let Some(title) = looks_like_fence_title(line) {
            pending_title = Some(title);
        } else {
            pending_title = None;
        }
    }
    if let Some((_, lang, title, lines)) = open_fence {
        let code = lines.join("\n");
        if !code.trim().is_empty() {
            fence_ix += 1;
            let is_prompt_lang = lang.as_deref().is_some_and(|l| {
                matches!(
                    l.to_ascii_lowercase().as_str(),
                    "text" | "txt" | "prompt" | "md" | "markdown"
                )
            });
            let has_prompt_title = title
                .as_deref()
                .is_some_and(|t| t.to_ascii_lowercase().contains("prompt"));
            let label = if has_prompt_title {
                format_prompt_label(title.as_deref().unwrap_or(""), Some(fence_ix))
            } else if is_prompt_lang {
                match title.as_deref() {
                    Some(t) if !t.is_empty() => clip_chars(t, 26),
                    _ => format!("Prompt {fence_ix}"),
                }
            } else if let Some(l) = lang.as_deref().filter(|l| !l.is_empty()) {
                format!("{fence_ix} · {l}")
            } else {
                format!("Bloque {fence_ix}")
            };
            raw_parts.push((label, code));
        }
    }

    // (b) Markdown heading sections outside fences + (c) blockquotes + (d) labeled prompt blocks.
    let mut heading_sections: Vec<(String, Vec<&str>)> = Vec::new();
    let mut current_heading: Option<(String, Vec<&str>)> = None;
    let mut in_fence: Option<String> = None;
    let mut quote_buf: Vec<String> = Vec::new();
    let mut quote_ix = 0usize;
    let mut para_buf: Vec<(&str, bool)> = Vec::new();
    let mut saw_heading = false;

    let flush_quote = |buf: &mut Vec<String>, ix: &mut usize, out: &mut Vec<(String, String)>| {
        if buf.is_empty() {
            return;
        }
        let text = buf.join("\n").trim().to_string();
        buf.clear();
        if text.chars().count() >= 15 {
            *ix += 1;
            out.push((format!("Cita {}", *ix), text));
        }
    };

    let flush_para = |buf: &mut Vec<(&str, bool)>, out: &mut Vec<(String, String)>| {
        if buf.is_empty() {
            return;
        }
        let inside_heading = buf.iter().any(|(_, h)| *h);
        let para = buf.iter().map(|(l, _)| *l).collect::<Vec<_>>().join("\n");
        buf.clear();
        if let Some(pair) = extract_labeled_paragraph(&para, inside_heading) {
            out.push(pair);
        }
    };

    for line in markdown.lines() {
        let trimmed_start = line.trim_start();
        if let Some(marker) = &in_fence {
            if let Some((_, body)) = &mut current_heading {
                body.push(line);
            }
            if fence_closes(trimmed_start, marker) {
                in_fence = None;
            }
            continue;
        }
        if let Some((marker, _)) = fence_open_marker(trimmed_start) {
            flush_quote(&mut quote_buf, &mut quote_ix, &mut raw_parts);
            flush_para(&mut para_buf, &mut raw_parts);
            if let Some((_, body)) = &mut current_heading {
                body.push(line);
            }
            in_fence = Some(marker);
            continue;
        }

        if is_md_heading(line) {
            flush_quote(&mut quote_buf, &mut quote_ix, &mut raw_parts);
            flush_para(&mut para_buf, &mut raw_parts);
            if let Some(prev) = current_heading.take() {
                heading_sections.push(prev);
            }
            saw_heading = true;
            current_heading = Some((line.trim().to_string(), Vec::new()));
            continue;
        }

        if let Some((_, body)) = &mut current_heading {
            body.push(line);
        }

        if trimmed_start.starts_with('>') {
            flush_para(&mut para_buf, &mut raw_parts);
            let after = trimmed_start.strip_prefix('>').unwrap_or(trimmed_start);
            let unquoted = after.strip_prefix(' ').unwrap_or(after);
            quote_buf.push(unquoted.to_string());
        } else {
            flush_quote(&mut quote_buf, &mut quote_ix, &mut raw_parts);
            if line.trim().is_empty() {
                flush_para(&mut para_buf, &mut raw_parts);
            } else {
                para_buf.push((line, saw_heading));
            }
        }
    }
    flush_quote(&mut quote_buf, &mut quote_ix, &mut raw_parts);
    flush_para(&mut para_buf, &mut raw_parts);
    if let Some(last) = current_heading.take() {
        heading_sections.push(last);
    }

    for (heading_line, body_lines) in heading_sections {
        let body = body_lines.join("\n").trim().to_string();
        if body.is_empty() || is_single_fenced_block(&body) {
            continue;
        }
        let title = clean_heading_title(&heading_line);
        if title.to_ascii_lowercase().contains("prompt") {
            raw_parts.push((format_prompt_label(&title, None), body));
        } else {
            raw_parts.push((
                format!("§ {}", clip_chars(&title, 24)),
                format!("{heading_line}\n{body}"),
            ));
        }
    }

    // (e) Multi-paragraph fallback when no structured apartados exist yet.
    if raw_parts.is_empty() {
        let mut paras: Vec<String> = Vec::new();
        let mut cur: Vec<&str> = Vec::new();
        for line in markdown.lines() {
            if line.trim().is_empty() {
                if !cur.is_empty() {
                    let p = cur.join("\n").trim().to_string();
                    cur.clear();
                    if p.chars().count() >= 25 {
                        paras.push(p);
                    }
                }
            } else {
                cur.push(line);
            }
        }
        if !cur.is_empty() {
            let p = cur.join("\n").trim().to_string();
            if p.chars().count() >= 25 {
                paras.push(p);
            }
        }
        if paras.len() >= 2 {
            for (ix, p) in paras.into_iter().take(10).enumerate() {
                raw_parts.push((format!("Apartado {}", ix + 1), p));
            }
        }
    }

    let full_trimmed = markdown.trim();
    let mut seen = HashSet::<String>::new();
    let mut parts = Vec::<CopyPart>::new();
    for (label, content) in raw_parts {
        let trimmed = content.trim();
        if trimmed.is_empty() || !seen.insert(trimmed.to_string()) {
            continue;
        }
        let preview_src = trimmed.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        parts.push(CopyPart {
            label,
            preview: clip_chars(preview_src.trim(), 36),
            content: trimmed.to_string(),
        });
        if parts.len() >= 12 {
            break;
        }
    }
    if parts.len() == 1 && parts[0].content.trim() == full_trimmed {
        parts.clear();
    }
    parts
}

