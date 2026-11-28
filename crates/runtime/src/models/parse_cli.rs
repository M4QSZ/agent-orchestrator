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

    let effort_order = ["low", "medium", "high", "xhigh"];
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
                " (low)",
                " (medium)",
                " (high)",
                " (xhigh)",
            ] {
                if let Some(s) = l.strip_suffix(tag) {
                    l = s.trim().to_string();
                    break;
                }
            }
            l.strip_prefix("Claude ").unwrap_or(&l).to_string()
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
                s.replace("GPT-", "GPT-")
                    .replace("-Sol", " Sol")
                    .replace("-Astra", " Astra")
                    .replace("-Luna", " Luna")
                    .replace("-Terra", " Terra")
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
        let mut efforts: Vec<String> = item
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
        if efforts.is_empty() {
            efforts = vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()];
        }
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

/// Descubre alias evergreen de Claude Code (`opus`/`sonnet`/`haiku`) y modelos vistos en `stats-cache.json`.
pub fn parse_claude_discovered_models(home: Option<&Path>) -> Vec<DiscoveredModel> {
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
