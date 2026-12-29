use super::*;

fn classify_tool_category(name: &str) -> &'static str {
    if name.starts_with("fs_") {
        "fs"
    } else if name.starts_with("pc_") {
        "pc"
    } else if name == "cluster" {
        "cluster"
    } else if name.contains("roblox") || name.contains("blender") || name.contains("unity") {
        "game"
    } else if name.contains("media")
        || name.contains("video")
        || name.contains("image")
        || name.contains("canva")
    {
        "media"
    } else if name.contains("evolve") {
        "evolve"
    } else if name.contains("web")
        || name.contains("browser")
        || name.contains("gmail")
        || name.contains("research")
        || name.contains("whatsapp")
    {
        "web"
    } else if name.contains("memory")
        || name.contains("personal")
        || name.contains("preset")
        || name.contains("docs_lookup")
    {
        "brain"
    } else if name.contains("lsp")
        || name.contains("rts")
        || name.contains("run_checks")
        || name.contains("retrace")
        || name.contains("diff_radar")
        || name.contains("debug_probes")
        || name.contains("git_bisect")
        || name.contains("cartridge")
        || name.contains("compiled_flow")
        || name.contains("style_profile")
        || name.contains("security_scan")
    {
        "dev"
    } else {
        "cockpit"
    }
}

fn compact_args_signature(tool: &Value) -> String {
    let required: std::collections::HashSet<&str> = tool["inputSchema"]["required"]
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let Some(props) = tool["inputSchema"]["properties"].as_object() else {
        return "[]".into();
    };
    let mut keys: Vec<&str> = props.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut items: Vec<String> = Vec::with_capacity(keys.len().min(8));
    for key in keys.iter().take(7) {
        if required.contains(key) {
            items.push(format!("{key}*"));
        } else {
            items.push((*key).to_string());
        }
    }
    if keys.len() > 7 {
        items.push(format!("+{}", keys.len() - 7));
    }
    format!("[{}]", items.join(","))
}

/// Tool 1 (`cockpit_search`): descubrimiento `$0` en formato TSV ultra-compacto.
/// Devuelve JSON Schema completo únicamente cuando `detail: true` para un tool concreto.
pub(in crate::mcp_server) fn handle_codemode_search(args: &Value, allow_pc_control: bool, depth: u32) -> Value {
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let category = args
        .get("category")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let detail = args.get("detail").and_then(Value::as_bool).unwrap_or(false);
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(15)
        .clamp(1, 100) as usize;
    let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;

    let all = search_catalog(allow_pc_control, depth);

    // Exact detail lookup returns only the single requested tool schema in readable JSON.
    if detail && !query.is_empty() {
        if let Some(exact) = all
            .iter()
            .find(|t| t["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(&query)))
        {
            return ok_text(serde_json::to_string_pretty(exact).unwrap_or_default());
        }
    }

    let tokens: Vec<&str> = query.split_whitespace().collect();
    let mut scored: Vec<(usize, &'static str, &Value)> = all
        .iter()
        .filter_map(|tool| {
            let name = tool["name"].as_str().unwrap_or("");
            let cat = classify_tool_category(name);
            if !category.is_empty() && cat != category && !cat.starts_with(&category) {
                return None;
            }
            if tokens.is_empty() {
                return Some((1, cat, tool));
            }
            let name_lc = name.to_ascii_lowercase();
            let desc_lc = tool["description"]
                .as_str()
                .unwrap_or("")
                .to_ascii_lowercase();
            let params_lc = tool["inputSchema"]["properties"]
                .as_object()
                .map(|m| {
                    m.keys()
                        .map(|k| k.to_ascii_lowercase())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let score = tokens.iter().fold(0usize, |acc, tok| {
                let exact_bonus = usize::from(name_lc == *tok) * 10;
                acc + exact_bonus
                    + usize::from(discovery_terms(name).split_whitespace().any(|word| word == *tok)) * 5
                    + usize::from(name_lc.contains(tok)) * 4
                    + usize::from(cat.contains(tok)) * 2
                    + usize::from(params_lc.contains(tok)) * 2
                    + usize::from(desc_lc.contains(tok))
            });
            (score > 0).then_some((score, cat, tool))
        })
        .collect();

    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(b.1))
            .then_with(|| {
                a.2["name"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b.2["name"].as_str().unwrap_or(""))
            })
    });

    if detail {
        if let Some((_, _, first)) = scored.first() {
            return ok_text(serde_json::to_string_pretty(first).unwrap_or_default());
        }
        return ok_text(format!(
            "No tool matched query `{query}`. Try broader keywords or call `cockpit_search` without `query` to list available tools."
        ));
    }

    let total = scored.len();
    let mut lines = Vec::with_capacity(limit.min(total) + 2);
    lines.push("cat\tname\targs\tdesc".to_string());
    let shown: Vec<_> = scored.into_iter().skip(offset).take(limit).collect();
    let shown_count = shown.len();
    for (_, cat, tool) in shown {
        let name = tool["name"].as_str().unwrap_or("");
        let sig = compact_args_signature(tool);
        let desc = sanitize_tsv_cell(tool["description"].as_str().unwrap_or(""), 90);
        lines.push(format!("{cat}\t{name}\t{sig}\t{desc}"));
    }
    if total > offset + shown_count || offset > 0 {
        lines.push(format!("# total={total} shown={shown_count} offset={offset}"));
    }
    ok_text(lines.join("\n"))
}
