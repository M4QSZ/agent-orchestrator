//! Estadísticas de 7 días de OpenCode (`stats --json` / tabla) y cuota en vivo de GitHub Copilot.

use std::process::Stdio;

use orchestrator_core::AgentKind;

use super::types::{ModelTokenStat, PlanQuotaWindow};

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

/// Parsea el JSON de cuota en vivo de `https://api.github.com/copilot_internal/user`.
pub fn parse_github_copilot_quota_json(raw: &str) -> Option<(String, Vec<PlanQuotaWindow>)> {
    let v: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
    let login = v.get("login").and_then(|s| s.as_str()).unwrap_or("GitHub");
    let sku = v
        .get("access_type_sku")
        .and_then(|s| s.as_str())
        .unwrap_or("");
    let plan_name = if sku.contains("free") {
        format!("Copilot Free ({login})")
    } else if !sku.is_empty() {
        format!("Copilot {sku} ({login})")
    } else {
        format!("Copilot ({login})")
    };
    let reset = v
        .get("quota_reset_date")
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let snaps = v.get("quota_snapshots")?;
    let mut windows = Vec::new();
    for (key, title) in [
        ("chat", "Copilot Chat"),
        ("completions", "Copilot Completions"),
        ("premium_interactions", "Copilot Premium"),
    ] {
        let Some(q) = snaps.get(key) else {
            continue;
        };
        let ent = q.get("entitlement").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let unlimited = q
            .get("unlimited")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        if !unlimited && ent <= 0.0 && key == "premium_interactions" {
            continue;
        }
        let rem = q.get("remaining").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let pct_rem = q
            .get("percent_remaining")
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        let label = if unlimited {
            format!("{title} (Ilimitado)")
        } else {
            format!("{title} ({rem:.0}/{ent:.0})")
        };
        let reset_at_epoch = reset.as_deref().and_then(|s| {
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|dt| dt.and_utc().timestamp())
        });
        windows.push(PlanQuotaWindow {
            label,
            used_percent: (100.0 - pct_rem) as f32,
            reset_label: reset.clone(),
            reset_at_epoch,
            window_minutes: Some(30 * 24 * 60),
        });
    }
    Some((plan_name, windows))
}

pub(super) fn read_github_copilot_quota(
    proxy: Option<&str>,
) -> Option<(String, Vec<PlanQuotaWindow>)> {
    let (gh_prog, gh_args) = crate::agent_runner::resolve_executable_for_pty(
        "gh",
        &["auth".into(), "token".into()],
    );
    let mut tok_cmd = crate::bridges::hidden_console_command(&gh_prog, &gh_args);
    tok_cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let tok_out = tok_cmd.output().ok()?;
    let token = String::from_utf8_lossy(&tok_out.stdout).trim().to_string();
    if token.is_empty() {
        return None;
    }

    let bearer = format!("Bearer {token}");
    let raw = crate::http_client::get_text(
        "https://api.github.com/copilot_internal/user",
        &[
            ("Authorization", bearer.as_str()),
            ("User-Agent", "Cockpit"),
        ],
        4,
        128 * 1024,
        false,
        proxy,
    )
    .ok()?;
    parse_github_copilot_quota_json(&raw)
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
    for (k, v) in super::profiles::env_for(AgentKind::OpenCode, profile) {
        cmd.env(k, v);
    }
    if let Some(p) = proxy {
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            cmd.env(k, p);
        }
        cmd.env("NO_PROXY", "localhost,127.0.0.1,::1");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    let raw = String::from_utf8_lossy(&out.stdout);
    let json_stats = parse_opencode_stats_json(&raw);
    if !json_stats.is_empty() {
        return json_stats;
    }
    parse_opencode_stats_output(&raw)
}
