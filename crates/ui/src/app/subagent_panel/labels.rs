use super::*;

pub(in crate::app) fn normalize_subagent_rel_path(raw: &str, ws_root_norm: &str) -> String {
    let norm = raw
        .trim()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string();
    if !ws_root_norm.is_empty()
        && let Some(rest) = strip_prefix_case_insensitive(&norm, ws_root_norm)
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return rest.trim_start_matches('/').to_string();
    }
    norm.trim_start_matches("./").to_string()
}

pub(in crate::app) fn dedup_subagent_files(files: &[String], ws_root_norm: &str) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut out = Vec::new();
    for raw in files.iter().rev() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let rel = normalize_subagent_rel_path(trimmed, ws_root_norm);
        if rel.is_empty() {
            continue;
        }
        if seen.insert(rel.to_lowercase()) {
            out.push(rel);
            if out.len() >= 40 {
                break;
            }
        }
    }
    out
}

pub(in crate::app) fn compact_subagent_model_label(kind: AgentKind, raw_model: &str) -> String {
    let base = raw_model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(raw_model.trim())
        .trim_end_matches(":free")
        .replace("-a55b", "");
    if base.is_empty() {
        return String::new();
    }
    if base.contains(' ') {
        return compact_model_label(kind, &base);
    }
    let raw_parts: Vec<&str> = base.split('-').filter(|p| !p.is_empty()).collect();
    if raw_parts.is_empty() {
        return base;
    }
    let mut parts: Vec<&str> = raw_parts;
    if parts.first().is_some_and(|p| p.eq_ignore_ascii_case("gemini")) && parts.len() > 1 {
        parts.remove(0);
        if parts.first().is_some_and(|p| *p == "4") && parts.len() > 1 {
            let next_low = parts[1].to_ascii_lowercase();
            let is_generic = matches!(
                next_low.as_str(),
                "flash" | "pro" | "ultra" | "mini" | "nano" | "lite" | "image" | "preview"
            ) || next_low.chars().next().is_some_and(|c| c.is_ascii_digit());
            if !is_generic {
                parts.remove(0);
            }
        }
    } else if parts.first().is_some_and(|p| p.eq_ignore_ascii_case("claude")) && parts.len() > 1 {
        parts.remove(0);
    } else if kind == AgentKind::CodexCli
        && parts
            .first()
            .is_some_and(|p| p.eq_ignore_ascii_case("gpt") || p.eq_ignore_ascii_case("codex"))
        && parts.len() > 1
    {
        parts.remove(0);
    }
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    let mut i = 0;
    while i < parts.len() {
        let tok = parts[i];
        let low = tok.to_ascii_lowercase();
        if i + 1 < parts.len()
            && tok.len() == 1
            && tok.chars().all(|c| c.is_ascii_digit())
            && parts[i + 1].len() == 1
            && parts[i + 1].chars().all(|c| c.is_ascii_digit())
        {
            out.push(format!("{tok}.{}", parts[i + 1]));
            i += 2;
            continue;
        }
        let formatted = match low.as_str() {
            "medium" => "Med".to_string(),
            "xhigh" => "XHigh".to_string(),
            "high" => "High".to_string(),
            "low" => "Low".to_string(),
            "deepseek" => "DeepSeek".to_string(),
            "free" => {
                i += 1;
                continue;
            }
            _ if tok.chars().next().is_some_and(|c| c.is_ascii_digit()) => tok.to_string(),
            _ => {
                let mut chars = tok.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        };
        if !formatted.is_empty() {
            out.push(formatted);
        }
        i += 1;
    }
    if out.is_empty() {
        base
    } else {
        out.join(" ")
    }
}
