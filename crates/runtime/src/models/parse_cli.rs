//! Parsers de modelos descubiertos para Antigravity (`agy models`), Codex cache y Claude Code.

use std::collections::BTreeMap;
use std::path::Path;

use orchestrator_core::AgentKind;

use super::store::{DiscoveredModel, prettify_model_slug};

/// Parsea la salida en vivo de `agy models`, agrupando variantes `-{low,medium,high,xhigh}`.
pub fn parse_agy_models_output(raw: &str) -> Vec<DiscoveredModel> {
    struct Entry {
        label: String,
        efforts: Vec<String>,
    }

    let effort_order = ["low", "medium", "high", "xhigh", "max", "ultra"];
    let mut grouped: BTreeMap<String, Entry> = BTreeMap::new();
    let mut ordered_keys: Vec<String> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("Fetching ")
            || trimmed.starts_with("Error")
            || trimmed.contains(' ') && !trimmed.contains('\t') && !trimmed.contains("  ")
        {
            continue;
        }
        let (slug_raw, label_raw) = if let Some((a, b)) = trimmed.split_once('\t') {
            (a.trim(), b.trim())
        } else if let Some(idx) = trimmed.find("  ") {
            (trimmed[..idx].trim(), trimmed[idx..].trim())
        } else {
            (trimmed, "")
        };
        if slug_raw.is_empty()
            || !slug_raw
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'/' | b':'))
        {
            continue;
        }

        let mut base_id = slug_raw.to_string();
        let mut found_effort: Option<&'static str> = None;
        for eff in effort_order {
            let suffix = format!("-{eff}");
            if let Some(stripped) = slug_raw.strip_suffix(&suffix) {
                base_id = stripped.to_string();
                found_effort = Some(eff);
                break;
            }
        }

        let clean_label = if label_raw.is_empty() {
            prettify_model_slug(&base_id)
        } else {
            let mut l = label_raw.to_string();
            for tag in [
                " (Low)",
                " (Medium)",
                " (High)",
                " (XHigh)",
                " (Max)",
                " (Ultra)",
                " (low)",
                " (medium)",
                " (high)",
                " (xhigh)",
                " (max)",
                " (ultra)",
            ] {
                if let Some(s) = l.strip_suffix(tag) {
                    l = s.trim().to_string();
                    break;
                }
            }
            let stripped = l.strip_prefix("Claude ").unwrap_or(&l).to_string();
            if base_id.to_ascii_lowercase().starts_with("claude-")
                && !stripped.ends_with("(AGY)")
            {
                format!("{stripped} (AGY)")
            } else {
                stripped
            }
        };

        if !grouped.contains_key(&base_id) {
            ordered_keys.push(base_id.clone());
            grouped.insert(
                base_id.clone(),
                Entry {
                    label: clean_label,
                    efforts: Vec::new(),
                },
            );
        }
        if let Some(eff) = found_effort
            && let Some(entry) = grouped.get_mut(&base_id)
            && !entry.efforts.iter().any(|e| e == eff)
        {
            entry.efforts.push(eff.to_string());
        }
    }

    ordered_keys
        .into_iter()
        .filter_map(|id| {
            let mut e = grouped.remove(&id)?;
            e.efforts.sort_by_key(|x| {
                effort_order
                    .iter()
                    .position(|o| o == x)
                    .unwrap_or(99)
            });
            let hint = if id.contains("carbon") {
                "Nuevo Antigravity Live".to_string()
            } else {
                "Cuenta Antigravity (Live)".to_string()
            };
            Some(DiscoveredModel {
                id,
                label: e.label,
                kind: AgentKind::Antigravity,
                hint,
                efforts: e.efforts,
                context_window: Some(1_000_000),
                is_free: false,
                source: "agy-cli".into(),
            })
        })
        .collect()
}

/// Parsea `~/.codex/models_cache.json` mantenido automáticamente por Codex CLI.
pub fn parse_codex_models_cache(json: &str) -> Vec<DiscoveredModel> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(arr) = val.get("models").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let mut ranked: Vec<(i64, DiscoveredModel)> = Vec::new();
    for item in arr {
        let vis = item.get("visibility").and_then(|v| v.as_str()).unwrap_or("");
        let supported = item
            .get("supported_in_api")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if vis != "list" || !supported {
            continue;
        }
        let Some(slug) = item.get("slug").and_then(|v| v.as_str()).map(str::trim) else {
            continue;
        };
        if slug.is_empty() {
            continue;
        }
        let display = item
            .get("display_name")
            .and_then(|v| v.as_str())
            .map(|s| {
                let trimmed = s.trim();
                if let Some(rest) = trimmed.strip_prefix("GPT-") {
                    format!("GPT-{}", rest.replace('-', " "))
                } else {
                    trimmed.to_string()
                }
            })
            .unwrap_or_else(|| prettify_model_slug(slug));
        let desc = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("Codex CLI")
            .trim();
        let clipped_desc: String = desc.chars().take(52).collect();
        let ctx = item.get("context_window").and_then(|v| v.as_u64());
        let prio = item.get("priority").and_then(|v| v.as_i64()).unwrap_or(99);
        let efforts: Vec<String> = item
            .get("supported_reasoning_levels")
            .and_then(|v| v.as_array())
            .map(|levels| {
                levels
                    .iter()
                    .filter_map(|l| l.get("effort").and_then(|e| e.as_str()))
                    .filter(|e| matches!(*e, "low" | "medium" | "high" | "xhigh" | "max" | "ultra"))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let hint = if let Some(c) = ctx {
            format!("{} · {}K ctx", clipped_desc.trim_end_matches('.'), c / 1000)
        } else {
            clipped_desc
        };

        ranked.push((
            prio,
            DiscoveredModel {
                id: slug.to_string(),
                label: display,
                kind: AgentKind::CodexCli,
                hint,
                efforts,
                context_window: ctx,
                is_free: false,
                source: "codex-cache".into(),
            },
        ));
    }
    ranked.sort_by_key(|(p, _)| *p);
    ranked.into_iter().map(|(_, m)| m).collect()
}

fn format_ctx_tag(ctx: Option<u64>) -> String {
    match ctx {
        Some(c) if c >= 1_000_000 => format!("{}M ctx", c / 1_000_000),
        Some(c) if c >= 1_000 => format!("{}K ctx", c / 1_000),
        _ => String::new(),
    }
}

/// Parsea un archivo del caché oficial `~/.claude/cache/model-catalog/*.json` de Claude Code.
/// Devuelve los modelos activos de la sección principal (`section != "overflow"`) más los alias
/// evergreen (`opus`, `sonnet`, `haiku`) apuntando al destino real del catálogo.
fn extract_claude_catalog_config<'a>(
    val: &'a serde_json::Value,
) -> Option<(&'a serde_json::Value, u8)> {
    if let Some(config) = val.pointer("/catalog/config") {
        let rank = match val.pointer("/catalog/surface").and_then(|v| v.as_str()) {
            Some("cc") => 2,
            Some("ccd") => 1,
            _ => 0,
        };
        return Some((config, rank));
    }
    let surfaces = val
        .pointer("/document/surfaces")
        .or_else(|| val.pointer("/surfaces"))
        .and_then(|v| v.as_object())?;
    for (name, rank) in [("cc", 2u8), ("ccd", 1u8)] {
        if let Some(cfg) = surfaces
            .get(name)
            .and_then(|s| s.pointer("/model_selector_config/0"))
            .filter(|c| c.get("models").and_then(|m| m.as_array()).is_some())
        {
            return Some((cfg, rank));
        }
    }
    for surf in surfaces.values() {
        if let Some(cfg) = surf
            .pointer("/model_selector_config/0")
            .filter(|c| c.get("models").and_then(|m| m.as_array()).is_some())
        {
            return Some((cfg, 0));
        }
    }
    None
}

pub fn parse_claude_model_catalog_json(json: &str) -> Vec<DiscoveredModel> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some((config, _)) = extract_claude_catalog_config(&val) else {
        return Vec::new();
    };
    let Some(arr) = config.get("models").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    // `*.badges.json` comparte formato y `fetchedAt` con el catálogo real, pero solo trae
    // `id`/`section`: sin esfuerzos ni contexto no debe ganarle al catálogo completo.
    if !arr
        .iter()
        .any(|m| ["name", "runtime", "thinking"].iter().any(|k| m.get(k).is_some()))
    {
        return Vec::new();
    }

    let mut primary: Vec<DiscoveredModel> = Vec::new();
    let mut fallback_all: Vec<DiscoveredModel> = Vec::new();

    for item in arr {
        let Some(id) = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let label = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| prettify_model_slug(id));
        let section = item.get("section").and_then(|v| v.as_str()).unwrap_or("main");
        let billing = item.get("billing").and_then(|v| v.as_str()).unwrap_or("");
        let runtime = item.get("runtime");
        let ctx = runtime
            .and_then(|r| r.get("max_input_tokens"))
            .and_then(|v| v.as_u64());
        let mut efforts: Vec<String> = runtime
            .and_then(|r| r.get("effort_levels"))
            .and_then(|v| v.as_array())
            .map(|levels| {
                levels
                    .iter()
                    .filter_map(|e| e.as_str())
                    .filter(|e| matches!(*e, "low" | "medium" | "high" | "xhigh" | "max" | "ultra"))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if efforts.is_empty()
            && let Some(opts) = item
                .pointer("/thinking/effort_options")
                .and_then(|v| v.as_array())
        {
            efforts = opts
                .iter()
                .filter_map(|o| o.get("id").and_then(|v| v.as_str()))
                .filter(|e| matches!(*e, "low" | "medium" | "high" | "xhigh" | "max" | "ultra"))
                .map(str::to_string)
                .collect();
        }
        let ctx_tag = format_ctx_tag(ctx);
        let hint = if billing == "usage_credits" {
            if ctx_tag.is_empty() {
                "Créditos de uso · Claude Live".into()
            } else {
                format!("Créditos de uso · {ctx_tag}")
            }
        } else if ctx_tag.is_empty() {
            "Claude Code (Live)".into()
        } else {
            format!("Claude Code (Live) · {ctx_tag}")
        };

        let model = DiscoveredModel {
            id: id.to_string(),
            label,
            kind: AgentKind::ClaudeCode,
            hint,
            efforts,
            context_window: ctx,
            is_free: false,
            source: "claude-catalog".into(),
        };
        if !section.eq_ignore_ascii_case("overflow") {
            primary.push(model.clone());
        }
        fallback_all.push(model);
    }

    let mut out = if primary.is_empty() {
        fallback_all
    } else {
        primary
    };
    if out.is_empty() {
        return out;
    }

    let alias_targets = config
        .get("provider_alias_targets")
        .and_then(|v| v.as_object());
    for (alias, fallback_label, fallback_hint) in [
        (
            "opus",
            "Claude Opus (Último Auto)",
            "Alias auto-actualizable al último Opus",
        ),
        (
            "sonnet",
            "Claude Sonnet (Último Auto)",
            "Alias auto-actualizable al último Sonnet",
        ),
        (
            "haiku",
            "Claude Haiku (Último Auto)",
            "Alias auto-actualizable al último Haiku",
        ),
    ] {
        let target_id = alias_targets
            .and_then(|m| m.get(alias))
            .and_then(|v| v.get("default"))
            .and_then(|v| v.as_str());
        let target_model = target_id.and_then(|tid| out.iter().find(|m| m.id == tid));
        let hint = match (target_model, target_id) {
            (Some(tm), _) => format!("Alias auto -> {}", tm.label),
            (None, Some(tid)) => format!("Alias auto -> {}", prettify_model_slug(tid)),
            (None, None) => fallback_hint.to_string(),
        };
        let efforts = target_model
            .map(|tm| tm.efforts.clone())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| vec!["low".into(), "medium".into(), "high".into(), "max".into()]);
        let ctx = target_model
            .and_then(|tm| tm.context_window)
            .or(Some(1_000_000));
        out.push(DiscoveredModel {
            id: alias.into(),
            label: fallback_label.into(),
            kind: AgentKind::ClaudeCode,
            hint,
            efforts,
            context_window: ctx,
            is_free: false,
            source: "claude-alias".into(),
        });
    }
    out
}

fn read_latest_claude_model_catalog(claude_dir: &Path) -> Vec<DiscoveredModel> {
    let catalog_dir = claude_dir.join("cache").join("model-catalog");
    let Ok(entries) = std::fs::read_dir(&catalog_dir) else {
        return Vec::new();
    };
    let mut best: Option<(u8, u64, Vec<DiscoveredModel>)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some((_, surface_rank)) = extract_claude_catalog_config(&val) else {
            continue;
        };
        let parsed = parse_claude_model_catalog_json(&raw);
        if parsed.is_empty() {
            continue;
        }
        let fetched_at = val
            .get("fetchedAt")
            .and_then(|v| v.as_u64())
            .unwrap_or_else(|| {
                entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0)
            });
        let replace = match &best {
            None => true,
            Some((best_rank, best_ts, _)) => {
                (surface_rank, fetched_at) > (*best_rank, *best_ts)
            }
        };
        if replace {
            best = Some((surface_rank, fetched_at, parsed));
        }
    }
    best.map(|(_, _, models)| models).unwrap_or_default()
}

/// Descubre modelos oficiales desde `~/.claude/cache/model-catalog/*.json` si existe;
/// en caso contrario usa alias evergreen (`opus`/`sonnet`/`haiku`) y `stats-cache.json`.
pub fn parse_claude_discovered_models(home: Option<&Path>) -> Vec<DiscoveredModel> {
    if let Some(dir) = home {
        let catalog = read_latest_claude_model_catalog(dir);
        if !catalog.is_empty() {
            return catalog;
        }
    }

    let mut out = vec![
        DiscoveredModel {
            id: "opus".into(),
            label: "Claude Opus (Último Auto)".into(),
            kind: AgentKind::ClaudeCode,
            hint: "Alias auto-actualizable al último Opus".into(),
            efforts: vec!["low".into(), "medium".into(), "high".into(), "max".into()],
            context_window: Some(1_000_000),
            is_free: false,
            source: "claude-alias".into(),
        },
        DiscoveredModel {
            id: "sonnet".into(),
            label: "Claude Sonnet (Último Auto)".into(),
            kind: AgentKind::ClaudeCode,
            hint: "Alias auto-actualizable al último Sonnet".into(),
            efforts: vec!["low".into(), "medium".into(), "high".into(), "max".into()],
            context_window: Some(1_000_000),
            is_free: false,
            source: "claude-alias".into(),
        },
        DiscoveredModel {
            id: "haiku".into(),
            label: "Claude Haiku (Último Auto)".into(),
            kind: AgentKind::ClaudeCode,
            hint: "Alias auto-actualizable al último Haiku".into(),
            efforts: vec!["low".into(), "medium".into(), "high".into(), "max".into()],
            context_window: Some(1_000_000),
            is_free: false,
            source: "claude-alias".into(),
        },
    ];

    let Some(dir) = home else {
        return out;
    };
    let stats_path = dir.join("stats-cache.json");
    if let Ok(raw) = std::fs::read_to_string(&stats_path)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(map) = val.get("modelUsage").and_then(|v| v.as_object())
    {
        for id in map.keys() {
            if !id.starts_with("claude-") || out.iter().any(|m| m.id == *id) {
                continue;
            }
            out.push(DiscoveredModel {
                id: id.clone(),
                label: prettify_model_slug(id),
                kind: AgentKind::ClaudeCode,
                hint: "Detectado en sesión Claude".into(),
                efforts: vec!["low".into(), "medium".into(), "high".into(), "max".into()],
                context_window: Some(1_000_000),
                is_free: false,
                source: "claude-stats".into(),
            });
        }
    }
    out
}
