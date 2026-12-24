//! Estadísticas locales de 7 días de OpenCode (`stats --json` / tabla).

use std::process::Stdio;

use orchestrator_core::AgentKind;

use super::types::ModelTokenStat;

fn parse_compact_count(raw: &str) -> u64 {
    let t = raw.trim().replace(',', "");
    if let Some(num) = t.strip_suffix('K').or_else(|| t.strip_suffix('k')) {
        (num.trim().parse::<f64>().unwrap_or(0.0) * 1_000.0).round() as u64
    } else if let Some(num) = t.strip_suffix('M').or_else(|| t.strip_suffix('m')) {
        (num.trim().parse::<f64>().unwrap_or(0.0) * 1_000_000.0).round() as u64
    } else {
        t.parse::<f64>().map(|v| v.round() as u64).unwrap_or(0)
    }
}

/// Parsea la tabla de texto clásica de `opencode stats` (respaldo para versiones anteriores).
pub fn parse_opencode_stats_output(raw: &str) -> Vec<ModelTokenStat> {
    let mut out = Vec::new();
    let mut in_models = false;
    let mut cur: Option<ModelTokenStat> = None;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.contains("MODEL USAGE") {
            in_models = true;
            continue;
        }
        if !in_models {
            continue;
        }
        if let Some(inner) = line.strip_prefix('│').and_then(|s| s.strip_suffix('│')) {
            let clean = inner.trim();
            if clean.is_empty() {
                continue;
            }
            let parts: Vec<&str> = clean.split_whitespace().collect();
            if parts.len() == 1 && clean.contains('/') {
                if let Some(prev) = cur.take() {
                    out.push(prev);
                }
                cur = Some(ModelTokenStat {
                    model: clean.to_string(),
                    ..Default::default()
                });
            } else if let Some(stat) = cur.as_mut()
                && parts.len() >= 2
            {
                let last = parts[parts.len() - 1];
                let head = parts[..parts.len() - 1].join(" ");
                match head.as_str() {
                    "Messages" => stat.turns = parse_compact_count(last) as u32,
                    "Input Tokens" => stat.input_tokens = parse_compact_count(last),
                    "Output Tokens" => stat.output_tokens = parse_compact_count(last),
                    "Cache Read" | "Cache Write" => stat.cache_tokens += parse_compact_count(last),
                    "Cost" => {
                        if let Ok(c) = last.trim_start_matches('$').parse::<f64>() {
                            stat.cost_usd = Some(c);
                        }
                    }
                    _ => {}
                }
            }
        } else if line.starts_with('├') || line.starts_with('└') {
            if let Some(prev) = cur.take() {
                out.push(prev);
            }
        }
    }
    if let Some(prev) = cur.take() {
        out.push(prev);
    }
    out
}

/// Parsea el JSON de `opencode stats --models --cost --days 7 --json --limit 25` (OpenCode v2.3.0+).
pub fn parse_opencode_stats_json(raw: &str) -> Vec<ModelTokenStat> {
    let clean = raw.trim_start_matches('\u{feff}').trim();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(clean) else {
        return Vec::new();
    };
    let Some(models) = v.get("models").and_then(|m| m.as_array()) else {
        return Vec::new();
    };
    let mut agg: std::collections::HashMap<String, ModelTokenStat> =
        std::collections::HashMap::new();
    for entry in models {
        let Some(mobj) = entry.get("model") else {
            continue;
        };
        let pid = mobj
            .get("providerID")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .trim();
        let mid = mobj.get("id").and_then(|s| s.as_str()).unwrap_or("").trim();
        if pid.is_empty() || mid.is_empty() {
            continue;
        }
        let key = format!("{pid}/{mid}");
        let steps = entry.get("steps").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        let toks = entry.get("tokens");
        let inp = toks
            .and_then(|t| t.get("input"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let out = toks
            .and_then(|t| t.get("output"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let reason = toks
            .and_then(|t| t.get("reasoning"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let c_read = toks
            .and_then(|t| t.get("cache"))
            .and_then(|c| c.get("read"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let c_write = toks
            .and_then(|t| t.get("cache"))
            .and_then(|c| c.get("write"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let cost = entry.get("cost").and_then(|x| x.as_f64());

        let stat = agg.entry(key.clone()).or_insert_with(|| ModelTokenStat {
            model: key,
            ..Default::default()
        });
        stat.turns = stat.turns.saturating_add(steps);
        stat.input_tokens = stat.input_tokens.saturating_add(inp);
        stat.output_tokens = stat
            .output_tokens
            .saturating_add(out)
            .saturating_add(reason);
        stat.cache_tokens = stat
            .cache_tokens
            .saturating_add(c_read)
            .saturating_add(c_write);
        if let Some(c) = cost {
            stat.cost_usd = Some(stat.cost_usd.unwrap_or(0.0) + c);
        }
    }
    let mut out: Vec<ModelTokenStat> = agg.into_values().collect();
    out.sort_by(|a, b| {
        let ta = a.input_tokens + a.output_tokens + a.cache_tokens;
        let tb = b.input_tokens + b.output_tokens + b.cache_tokens;
        tb.cmp(&ta).then_with(|| b.turns.cmp(&a.turns))
    });
    out
}

pub(super) fn read_opencode_stats_7d(
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Vec<ModelTokenStat> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const STATS_CACHE_TTL: Duration = Duration::from_secs(90);
    type CacheKey = (Option<String>, Option<String>);
    static STATS_CACHE: OnceLock<Mutex<HashMap<CacheKey, (Instant, Vec<ModelTokenStat>)>>> =
        OnceLock::new();

    let key = (profile.map(str::to_string), proxy.map(str::to_string));
    if !cfg!(test)
        && let Ok(guard) = STATS_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock()
        && let Some((at, stats)) = guard.get(&key)
        && at.elapsed() < STATS_CACHE_TTL
    {
        return stats.clone();
    }

    let raw_args: Vec<String> = [
        "stats",
        "--models",
        "--cost",
        "--days",
        "7",
        "--json",
        "--limit",
        "25",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    let (oc_prog, oc_args) =
        crate::agent_runner::resolve_executable_for_pty("opencode", &raw_args);
    let mut cmd = crate::bridges::hidden_console_command(&oc_prog, &oc_args);
    super::profiles::configure_account_command(&mut cmd, AgentKind::OpenCode, profile, proxy);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let stats = match super::profiles::run_command_output_timeout(
        &mut cmd,
        Duration::from_secs(8),
    ) {
        Ok(out) => {
            let raw = String::from_utf8_lossy(&out.stdout);
            let json_stats = parse_opencode_stats_json(&raw);
            if !json_stats.is_empty() {
                json_stats
            } else {
                parse_opencode_stats_output(&raw)
            }
        }
        Err(_) => Vec::new(),
    };
    if !cfg!(test)
        && let Ok(mut guard) = STATS_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock()
    {
        if guard.len() >= 16 && !guard.contains_key(&key) {
            guard.retain(|_, (at, _)| at.elapsed() < STATS_CACHE_TTL);
        }
        guard.insert(key, (Instant::now(), stats.clone()));
    }
    stats
}
