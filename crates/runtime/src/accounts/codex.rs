//! Lectura de cuotas 5h/7d, uso de modelos y metadatos JWT de Codex CLI (`~/.codex`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Local, Utc};
use orchestrator_core::AgentKind;

use super::profiles::profile_dir;
use super::types::{ModelTokenStat, PlanQuotaWindow};

fn format_reset_epoch(epoch: i64) -> Option<String> {
    let dt_utc = DateTime::<Utc>::from_timestamp(epoch, 0)?;
    let dt_local: DateTime<Local> = dt_utc.into();
    Some(dt_local.format("%d/%m %H:%M").to_string())
}

fn format_window_label(window_minutes: u64, fallback: &str) -> String {
    if window_minutes >= 10000 {
        let days = (window_minutes + 720) / 1440;
        format!("Límite {days}d")
    } else if window_minutes >= 60 {
        format!("Ventana {}h", window_minutes / 60)
    } else if window_minutes > 0 {
        format!("Ventana {window_minutes}m")
    } else {
        fallback.to_string()
    }
}

fn is_primary_codex_limit(rl: &serde_json::Value) -> bool {
    match rl.get("limit_id").and_then(|v| v.as_str()) {
        None | Some("") | Some("codex") => true,
        Some(_) => false,
    }
}

fn rate_limits_has_windows(rl: &serde_json::Value) -> bool {
    rl.get("primary").is_some_and(|v| !v.is_null())
        || rl.get("secondary").is_some_and(|v| !v.is_null())
}

fn parse_rate_limit_window(
    val: &serde_json::Value,
    fallback: &str,
    now_utc: i64,
) -> Option<PlanQuotaWindow> {
    if val.is_null() {
        return None;
    }
    let used = val.get("used_percent").and_then(|v| v.as_f64())? as f32;
    let mins = val
        .get("window_minutes")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let reset_epoch = val.get("resets_at").and_then(|v| v.as_i64());
    let expired = reset_epoch.is_some_and(|epoch| epoch <= now_utc);
    let (used_percent, reset_label, reset_at_epoch) = if expired {
        (0.0, None, None)
    } else {
        (
            used.clamp(0.0, 100.0),
            reset_epoch.and_then(format_reset_epoch),
            reset_epoch,
        )
    };
    Some(PlanQuotaWindow {
        label: format_window_label(mins, fallback),
        used_percent,
        reset_label,
        reset_at_epoch,
        window_minutes: (mins > 0).then(|| mins.min(u32::MAX as u64) as u32),
    })
}

pub(super) fn codex_home_dir(profile: Option<&str>) -> Option<PathBuf> {
    if let Some(name) = profile {
        return Some(profile_dir(AgentKind::CodexCli, name));
    }
    if let Some(codex_home) = std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(codex_home));
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join(".codex"))
}

pub(super) fn collect_recent_jsonl_with_meta(dir: &Path, out: &mut Vec<(u128, u64, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_recent_jsonl_with_meta(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            let (mtime_nanos, len) = std::fs::metadata(&p)
                .ok()
                .map(|m| {
                    let nanos = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    (nanos, m.len())
                })
                .unwrap_or((0, 0));
            out.push((mtime_nanos, len, p));
        }
    }
}

#[derive(Clone)]
struct CodexSessionCacheEntry {
    mtime_nanos: u128,
    len: u64,
    chosen_rl: Option<serde_json::Value>,
    models: Option<Vec<ModelTokenStat>>,
}

const CODEX_JSONL_CACHE_MAX: usize = 64;
static CODEX_JSONL_CACHE: OnceLock<Mutex<HashMap<PathBuf, CodexSessionCacheEntry>>> =
    OnceLock::new();

fn parse_codex_session_file(
    path: &Path,
    count_tokens: bool,
) -> (Option<serde_json::Value>, Option<Vec<ModelTokenStat>>) {
    let Ok(file) = File::open(path) else {
        return (None, count_tokens.then(Vec::new));
    };
    let mut last_primary_rl: Option<serde_json::Value> = None;
    let mut last_fallback_rl: Option<serde_json::Value> = None;
    let mut current_model = String::new();
    let mut prev_tot = (0u64, 0u64, 0u64);
    let mut by_model: std::collections::BTreeMap<String, ModelTokenStat> =
        std::collections::BTreeMap::new();

    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if line.len() > 200_000
            || (!line.contains("\"rate_limits\"")
                && (!count_tokens
                    || (!line.contains("\"turn_context\"") && !line.contains("\"token_count\""))))
        {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let typ = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if typ == "turn_context" {
            if count_tokens
                && let Some(m) = v
                    .get("payload")
                    .and_then(|p| p.get("model"))
                    .and_then(|s| s.as_str())
                    .filter(|s| !s.is_empty())
            {
                current_model = m.to_string();
            }
            continue;
        }
        if typ != "event_msg" {
            continue;
        }
        let Some(payload) = v.get("payload") else {
            continue;
        };
        if payload.get("type").and_then(|t| t.as_str()) != Some("token_count") {
            continue;
        }
        if let Some(rl) = payload.get("rate_limits").filter(|r| !r.is_null()) {
            let has_wins = rate_limits_has_windows(rl);
            if is_primary_codex_limit(rl) {
                if has_wins || last_primary_rl.is_none() {
                    last_primary_rl = Some(rl.clone());
                }
            } else if has_wins || last_fallback_rl.is_none() {
                last_fallback_rl = Some(rl.clone());
            }
        }
        if count_tokens
            && let Some(tot) = payload.get("info").and_then(|i| i.get("total_token_usage"))
        {
            let tot_in = tot
                .get("input_tokens")
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let tot_cache = tot
                .get("cached_input_tokens")
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let tot_out = tot
                .get("output_tokens")
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let d_in = tot_in.saturating_sub(prev_tot.0);
            let d_cache = tot_cache.saturating_sub(prev_tot.1);
            let d_out = tot_out.saturating_sub(prev_tot.2);
            if d_in > 0 || d_cache > 0 || d_out > 0 {
                let model_name = if current_model.is_empty() {
                    "Codex Auto".to_string()
                } else {
                    current_model.clone()
                };
                let entry =
                    by_model
                        .entry(model_name.clone())
                        .or_insert_with(|| ModelTokenStat {
                            model: model_name,
                            ..Default::default()
                        });
                entry.input_tokens += d_in;
                entry.cache_tokens += d_cache;
                entry.output_tokens += d_out;
                entry.turns += 1;
                prev_tot = (
                    prev_tot.0.max(tot_in),
                    prev_tot.1.max(tot_cache),
                    prev_tot.2.max(tot_out),
                );
            }
        }
    }

    let chosen_rl = last_primary_rl
        .as_ref()
        .filter(|rl| rate_limits_has_windows(rl))
        .or_else(|| {
            last_fallback_rl
                .as_ref()
                .filter(|rl| rate_limits_has_windows(rl))
        })
        .or(last_primary_rl.as_ref())
        .or(last_fallback_rl.as_ref())
        .cloned();
    let models = count_tokens.then(|| by_model.into_values().collect());
    (chosen_rl, models)
}

fn read_codex_session_cached(
    path: &Path,
    mtime_nanos: u128,
    len: u64,
    count_tokens: bool,
) -> (Option<serde_json::Value>, Option<Vec<ModelTokenStat>>) {
    let cache = CODEX_JSONL_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.get(path)
            && entry.mtime_nanos == mtime_nanos
            && entry.len == len
            && (!count_tokens || entry.models.is_some())
        {
            return (entry.chosen_rl.clone(), entry.models.clone());
        }
    }
    let (chosen_rl, models) = parse_codex_session_file(path, count_tokens);
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= CODEX_JSONL_CACHE_MAX && !guard.contains_key(path) {
        if let Some(oldest_key) = guard
            .iter()
            .min_by_key(|(_, entry)| entry.mtime_nanos)
            .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest_key);
        }
    }
    guard.insert(
        path.to_path_buf(),
        CodexSessionCacheEntry {
            mtime_nanos,
            len,
            chosen_rl: chosen_rl.clone(),
            models: models.clone(),
        },
    );
    (chosen_rl, models)
}

/// Lee el plan, ventanas 5h/7d y nota de créditos desde un directorio `CODEX_HOME`.
pub fn read_codex_quota_from_dir(
    codex_home: &Path,
) -> (Option<String>, Vec<PlanQuotaWindow>, Option<String>) {
    let (plan, wins, note, _) = read_codex_quota_and_models_from_dir(codex_home);
    (plan, wins, note)
}

/// Lee plan, cuotas 5h/7d y desglose real de tokens por modelo desde sesiones JSONL de Codex.
pub fn read_codex_quota_and_models_from_dir(
    codex_home: &Path,
) -> (
    Option<String>,
    Vec<PlanQuotaWindow>,
    Option<String>,
    Vec<ModelTokenStat>,
) {
    read_codex_quota_and_models_from_dir_at(codex_home, Utc::now().timestamp())
}

pub(super) fn read_codex_quota_and_models_from_dir_at(
    codex_home: &Path,
    now_utc: i64,
) -> (
    Option<String>,
    Vec<PlanQuotaWindow>,
    Option<String>,
    Vec<ModelTokenStat>,
) {
    let mut files = Vec::new();
    collect_recent_jsonl_with_meta(&codex_home.join("sessions"), &mut files);
    files.sort_by(|a, b| b.0.cmp(&a.0));

    let mut latest_plan: Option<String> = None;
    let mut latest_windows: Vec<PlanQuotaWindow> = Vec::new();
    let mut latest_note: Option<String> = None;
    let mut by_model: std::collections::BTreeMap<String, ModelTokenStat> =
        std::collections::BTreeMap::new();

    for (file_idx, (mtime_nanos, len, path)) in files.into_iter().take(32).enumerate() {
        let count_tokens = file_idx < 12;
        if !count_tokens && !latest_windows.is_empty() && latest_plan.is_some() {
            break;
        }
        let (chosen_rl, file_models) =
            read_codex_session_cached(&path, mtime_nanos, len, count_tokens);
        if count_tokens
            && let Some(models) = file_models
        {
            for stat in models {
                let entry = by_model
                    .entry(stat.model.clone())
                    .or_insert_with(|| ModelTokenStat {
                        model: stat.model,
                        ..Default::default()
                    });
                entry.input_tokens += stat.input_tokens;
                entry.cache_tokens += stat.cache_tokens;
                entry.output_tokens += stat.output_tokens;
                entry.turns += stat.turns;
            }
        }

        if let Some(rl) = chosen_rl.as_ref() {
            if latest_plan.is_none() {
                latest_plan = rl
                    .get("plan_type")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| {
                        let mut chars = s.chars();
                        match chars.next() {
                            Some(c) => format!("ChatGPT {}{}", c.to_uppercase(), chars.as_str()),
                            None => s.to_string(),
                        }
                    });
            }
            if latest_windows.is_empty() {
                let mut windows = Vec::new();
                if let Some(w) = rl
                    .get("primary")
                    .and_then(|v| parse_rate_limit_window(v, "Ventana 5h", now_utc))
                {
                    windows.push(w);
                }
                if let Some(w) = rl
                    .get("secondary")
                    .and_then(|v| parse_rate_limit_window(v, "Límite 7d", now_utc))
                {
                    windows.push(w);
                }
                if !windows.is_empty() {
                    latest_windows = windows;
                }
            }
            if latest_note.is_none() {
                latest_note = rl.get("credits").and_then(|c| {
                    let has = c
                        .get("has_credits")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let bal = c.get("balance").and_then(|v| v.as_str()).unwrap_or("0");
                    has.then(|| format!("Créditos extra: ${bal}"))
                });
            }
        }
    }

    let mut models_usage: Vec<ModelTokenStat> = by_model.into_values().collect();
    models_usage.sort_by(|a, b| {
        (b.input_tokens + b.output_tokens).cmp(&(a.input_tokens + a.output_tokens))
    });
    (latest_plan, latest_windows, latest_note, models_usage)
}

/// Comprueba de forma local (sin secretos en logs) si `auth.json` contiene tokens/API key activos.
pub(super) fn codex_auth_has_tokens(codex_home: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(codex_home.join("auth.json")) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    let has_api_key = v
        .get("OPENAI_API_KEY")
        .and_then(|s| s.as_str())
        .is_some_and(|s| !s.trim().is_empty());
    let has_tokens = v.get("tokens").is_some_and(|t| {
        ["access_token", "refresh_token", "id_token"]
            .iter()
            .any(|k| {
                t.get(*k)
                    .and_then(|s| s.as_str())
                    .is_some_and(|s| !s.trim().is_empty())
            })
    });
    has_api_key || has_tokens
}

/// Analiza todas las líneas de `codex login status` (p. ej. si línea 1 es un WARNING o aviso de update).
pub(super) fn parse_codex_login_status(status_txt: &str) -> (bool, Option<String>) {
    let clean = orchestrator_core::AnsiParser::strip_ansi(status_txt);
    let lines: Vec<&str> = clean
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    for line in &lines {
        let low = line.to_ascii_lowercase();
        if low.contains("logged in") && !low.contains("not logged in") {
            return (true, Some((*line).to_string()));
        }
    }
    for line in &lines {
        let low = line.to_ascii_lowercase();
        if low.contains("not logged in") || low.contains("logged out") {
            return (false, Some((*line).to_string()));
        }
    }
    (false, lines.first().map(|s| (*s).to_string()))
}

pub(super) fn read_codex_auth_meta(codex_home: &Path) -> (Option<String>, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(codex_home.join("auth.json")) else {
        return (None, None);
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (None, None);
    };
    let Some(jwt) = v
        .get("tokens")
        .and_then(|t| t.get("id_token"))
        .and_then(|s| s.as_str())
    else {
        return (None, None);
    };
    let Some(payload_b64) = jwt.split('.').nth(1) else {
        return (None, None);
    };
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(payload_b64.trim_end_matches('=')) else {
        return (None, None);
    };
    let Ok(claims) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return (None, None);
    };
    let email = claims
        .get("email")
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let plan = claims
        .get("https://api.openai.com/auth")
        .and_then(|a| a.get("chatgpt_plan_type"))
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let mut chars = s.chars();
            match chars.next() {
                Some(c) => format!("ChatGPT {}{}", c.to_uppercase(), chars.as_str()),
                None => s.to_string(),
            }
        });
    (email, plan)
}
