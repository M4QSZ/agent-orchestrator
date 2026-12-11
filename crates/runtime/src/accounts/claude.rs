//! Lectura de metadatos locales y uso reciente por modelo de Claude Code (`~/.claude`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, Local, NaiveDateTime, TimeZone, Utc};
use orchestrator_core::AgentKind;

use super::codex::collect_recent_jsonl;
use super::profiles::profile_dir;
use super::types::{ModelTokenStat, PlanQuotaWindow, normalize_expired_quota_windows};
use crate::skills::app_data_dir;

pub(super) fn claude_home_dir(profile: Option<&str>) -> Option<PathBuf> {
    if let Some(name) = profile {
        return Some(profile_dir(AgentKind::ClaudeCode, name));
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

pub(super) fn read_claude_local_meta(
    base_dir: &Path,
) -> (Option<String>, Option<String>, Option<String>) {
    let candidates = [
        base_dir.join(".claude.json"),
        base_dir.join(".claude").join(".claude.json"),
    ];
    for path in candidates {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some(oa) = v.get("oauthAccount") else {
            continue;
        };
        let email = oa
            .get("emailAddress")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let org = oa
            .get("organizationType")
            .and_then(|s| s.as_str())
            .map(|s| match s {
                "claude_pro" => "Claude Pro".to_string(),
                "claude_max" => "Claude Max".to_string(),
                "claude_team" => "Claude Team".to_string(),
                "claude_enterprise" => "Claude Enterprise".to_string(),
                other => other.replace('_', " "),
            });
        let billing = oa
            .get("billingType")
            .and_then(|s| s.as_str())
            .map(str::to_string);
        return (email, org, billing);
    }
    (None, None, None)
}

fn format_claude_model_name(raw: &str) -> String {
    let clean = raw.split('[').next().unwrap_or(raw);
    match clean {
        s if s.contains("fable") => "Fable 5.2".into(),
        s if s.contains("opus-5-5") => "Opus 5.5".into(),
        s if s.contains("sonnet-5-5") => "Sonnet 5.5".into(),
        s if s.contains("haiku-5-5") => "Haiku 5.5".into(),
        s if s.contains("opus-4-8") => "Opus 4.8".into(),
        other => other.to_string(),
    }
}

pub(super) fn read_claude_recent_model_usage(claude_home: &Path) -> Vec<ModelTokenStat> {
    let projects_dir = if claude_home.join(".claude").join("projects").is_dir() {
        claude_home.join(".claude").join("projects")
    } else {
        claude_home.join("projects")
    };
    let mut files = Vec::new();
    collect_recent_jsonl(&projects_dir, &mut files);
    files.sort_by(|a, b| b.0.cmp(&a.0));

    // Deduplicar por `message.id` para no contar varias veces chunks del mismo streaming.
    let mut seen_msgs: std::collections::HashMap<String, (String, u64, u64, u64)> =
        std::collections::HashMap::new();
    let mut synth_idx = 0usize;
    for (_, path) in files.into_iter().take(12) {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        for line in BufReader::new(file).lines().map_while(Result::ok) {
            if !line.contains("\"usage\"") || !line.contains("\"model\"") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let msg = v.get("message").unwrap_or(&v);
            let Some(model_raw) = msg.get("model").and_then(|m| m.as_str()) else {
                continue;
            };
            if model_raw.starts_with('<') || model_raw.is_empty() {
                continue;
            }
            let Some(u) = msg.get("usage") else {
                continue;
            };
            let inp = u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
            let out = u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
            let cache = u
                .get("cache_read_input_tokens")
                .and_then(|x| x.as_u64())
                .unwrap_or(0)
                + u.get("cache_creation_input_tokens")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0);
            let label = format_claude_model_name(model_raw);
            let msg_key = msg
                .get("id")
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    synth_idx += 1;
                    format!("_line_{synth_idx}")
                });
            let replace = seen_msgs.get(&msg_key).is_none_or(|prev| {
                out >= prev.2 && (inp + out + cache) >= (prev.1 + prev.2 + prev.3)
            });
            if replace {
                seen_msgs.insert(msg_key, (label, inp, out, cache));
            }
        }
    }

    let mut by_model: std::collections::BTreeMap<String, ModelTokenStat> =
        std::collections::BTreeMap::new();
    for (label, inp, out, cache) in seen_msgs.into_values() {
        let entry = by_model
            .entry(label.clone())
            .or_insert_with(|| ModelTokenStat {
                model: label,
                ..Default::default()
            });
        entry.input_tokens += inp;
        entry.output_tokens += out;
        entry.cache_tokens += cache;
        entry.turns += 1;
    }
    by_model.into_values().collect()
}

/// Filtra las ventanas de cuota de Claude que aplican a una familia de modelo concreta.
pub fn claude_quota_windows_for_model<'a>(
    windows: &'a [PlanQuotaWindow],
    model: &str,
) -> impl Iterator<Item = &'a PlanQuotaWindow> {
    let model = model.to_ascii_lowercase();
    windows.iter().filter(move |window| match window.label.as_str() {
        "Sonnet 7d" => model == "sonnet" || model.starts_with("claude-sonnet-"),
        "Opus 7d" => model == "opus" || model.starts_with("claude-opus-"),
        _ => true,
    })
}

fn claude_quota_cache_path() -> PathBuf {
    app_data_dir().join("claude_quota_cache.json")
}

fn claude_profile_key(profile: Option<&str>) -> String {
    profile.unwrap_or("default").to_string()
}

fn format_claude_reset_epoch(epoch: i64) -> Option<String> {
    let dt_utc = DateTime::<Utc>::from_timestamp(epoch, 0)?;
    let dt_local: DateTime<Local> = dt_utc.into();
    Some(dt_local.format("%d/%m %H:%M").to_string())
}

fn claude_window_meta_from_type(raw_type: &str) -> Option<(&'static str, u32)> {
    let norm = raw_type.trim().to_ascii_lowercase().replace('-', "_");
    let norm = norm.replace(' ', "_");
    if norm.contains("five_hour") || norm == "5h" {
        Some(("Ventana 5h", 300))
    } else if norm.contains("sonnet") {
        Some(("Sonnet 7d", 10_080))
    } else if norm.contains("opus") {
        Some(("Opus 7d", 10_080))
    } else if norm.contains("seven_day") || norm == "7d" || norm.contains("weekly") {
        Some(("Límite 7d", 10_080))
    } else {
        None
    }
}

fn claude_window_sort_key(label: &str) -> u8 {
    match label {
        "Ventana 5h" => 0,
        "Límite 7d" => 1,
        "Sonnet 7d" => 2,
        "Opus 7d" => 3,
        _ => 4,
    }
}

/// Inserta o actualiza una ventana de cuota de Claude preservando orden canónico (`5h`, `7d`, `Sonnet 7d`, `Opus 7d`).
pub fn upsert_claude_quota_window(windows: &mut Vec<PlanQuotaWindow>, win: PlanQuotaWindow) {
    if let Some(existing) = windows.iter_mut().find(|w| w.label == win.label) {
        *existing = win;
    } else {
        windows.push(win);
    }
    windows.sort_by_key(|w| claude_window_sort_key(&w.label));
}

fn parse_claude_rate_limit_info(
    info: &serde_json::Value,
    now_utc: i64,
) -> Option<PlanQuotaWindow> {
    let raw_type = info
        .get("rateLimitType")
        .or_else(|| info.get("rate_limit_type"))
        .and_then(|v| v.as_str())?;
    let (label, window_minutes) = claude_window_meta_from_type(raw_type)?;
    let status = info
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let used_opt = info
        .get("utilization")
        .and_then(|v| v.as_f64())
        .map(|u| (if u <= 1.0 { u * 100.0 } else { u }) as f32)
        .or_else(|| status.contains("reject").then_some(100.0));
    let used_percent = used_opt?.clamp(0.0, 100.0);
    let reset_epoch = info
        .get("resetsAt")
        .or_else(|| info.get("resets_at"))
        .and_then(|v| {
            v.as_i64().or_else(|| {
                v.as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok().map(|dt| dt.timestamp()))
            })
        });
    let mut win = PlanQuotaWindow {
        label: label.to_string(),
        used_percent,
        reset_label: reset_epoch.and_then(format_claude_reset_epoch),
        reset_at_epoch: reset_epoch,
        window_minutes: Some(window_minutes),
    };
    normalize_expired_quota_windows(std::slice::from_mut(&mut win), now_utc);
    Some(win)
}

fn parse_ddmm_utc_reset(raw: &str, now_utc: i64) -> Option<i64> {
    let cleaned = raw
        .trim()
        .strip_prefix("resets")
        .unwrap_or(raw)
        .trim()
        .strip_suffix("UTC")
        .unwrap_or(raw.trim())
        .trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(cleaned) {
        return Some(dt.timestamp());
    }
    let now_dt = DateTime::<Utc>::from_timestamp(now_utc, 0)?;
    let year = now_dt.year();
    for candidate_year in [year, year + 1, year - 1] {
        let with_year = format!("{candidate_year}-{cleaned}");
        if let Ok(naive) = NaiveDateTime::parse_from_str(&with_year, "%Y-%d/%m %H:%M") {
            let dt = Utc.from_utc_datetime(&naive);
            let diff = dt.timestamp() - now_utc;
            if (-14 * 86_400..=30 * 86_400).contains(&diff) {
                return Some(dt.timestamp());
            }
        }
    }
    None
}

/// Parsea el resumen emitido por `AgentEvent::Quota` de Claude Code (`parser_claude::handle_rate_limit`).
pub(super) fn parse_claude_quota_summary(summary: &str, now_utc: i64) -> Option<PlanQuotaWindow> {
    let parts: Vec<&str> = summary.split(" · ").map(str::trim).collect();
    let mut meta: Option<(&'static str, u32)> = None;
    let mut used_percent: Option<f32> = None;
    let mut reset_epoch: Option<i64> = None;
    let mut rejected = false;

    for part in parts {
        let low = part.to_ascii_lowercase();
        if low.contains("rejected") {
            rejected = true;
        }
        if meta.is_none() {
            meta = claude_window_meta_from_type(&low);
        }
        if let Some(pct_str) = low.strip_suffix("% used")
            && let Ok(v) = pct_str.trim().parse::<f32>()
        {
            used_percent = Some(v.clamp(0.0, 100.0));
        } else if low.starts_with("resets ") {
            reset_epoch = parse_ddmm_utc_reset(part, now_utc);
        }
    }

    let (label, window_minutes) = meta?;
    let used_percent = used_percent.or_else(|| rejected.then_some(100.0))?;
    let mut win = PlanQuotaWindow {
        label: label.to_string(),
        used_percent,
        reset_label: reset_epoch.and_then(format_claude_reset_epoch),
        reset_at_epoch: reset_epoch,
        window_minutes: Some(window_minutes),
    };
    normalize_expired_quota_windows(std::slice::from_mut(&mut win), now_utc);
    Some(win)
}

fn load_claude_quota_cache_from(path: &Path) -> HashMap<String, Vec<PlanQuotaWindow>> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_claude_quota_cache_to(path: &Path, map: &HashMap<String, Vec<PlanQuotaWindow>>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(raw) = serde_json::to_string_pretty(map) {
        let _ = std::fs::write(path, raw);
    }
}

/// Registra un `AgentEvent::Quota` en vivo de Claude Code, actualiza la caché en disco y devuelve la ventana resultante.
pub fn record_claude_quota_summary(profile: Option<&str>, summary: &str) -> Option<PlanQuotaWindow> {
    let now_utc = Utc::now().timestamp();
    let win = parse_claude_quota_summary(summary, now_utc)?;
    let path = claude_quota_cache_path();
    let mut cache = load_claude_quota_cache_from(&path);
    let entry = cache.entry(claude_profile_key(profile)).or_default();
    normalize_expired_quota_windows(entry, now_utc);
    upsert_claude_quota_window(entry, win.clone());
    save_claude_quota_cache_to(&path, &cache);
    Some(win)
}

fn read_claude_jsonl_rate_limits(claude_home: &Path, now_utc: i64) -> Vec<PlanQuotaWindow> {
    let projects_dir = if claude_home.join(".claude").join("projects").is_dir() {
        claude_home.join(".claude").join("projects")
    } else {
        claude_home.join("projects")
    };
    let mut files = Vec::new();
    collect_recent_jsonl(&projects_dir, &mut files);
    files.sort_by(|a, b| b.0.cmp(&a.0));

    let mut windows = Vec::new();
    for (_, path) in files.into_iter().take(12) {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        for line in BufReader::new(file).lines().map_while(Result::ok) {
            if !line.contains("rate_limit_info") && !line.contains("rate_limit_event") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let Some(info) = v.get("rate_limit_info") else {
                continue;
            };
            if let Some(win) = parse_claude_rate_limit_info(info, now_utc)
                && !windows.iter().any(|w: &PlanQuotaWindow| w.label == win.label)
            {
                upsert_claude_quota_window(&mut windows, win);
            }
        }
        if windows.len() >= 4 {
            break;
        }
    }
    windows
}

pub(super) fn read_claude_quota_windows(
    claude_home: Option<&Path>,
    profile: Option<&str>,
) -> Vec<PlanQuotaWindow> {
    let now_utc = Utc::now().timestamp();
    let mut windows = load_claude_quota_cache_from(&claude_quota_cache_path())
        .remove(&claude_profile_key(profile))
        .unwrap_or_default();
    normalize_expired_quota_windows(&mut windows, now_utc);

    if let Some(home) = claude_home {
        for win in read_claude_jsonl_rate_limits(home, now_utc) {
            let replace = windows
                .iter()
                .find(|existing| existing.label == win.label)
                .is_none_or(|existing| {
                    win.reset_at_epoch.unwrap_or(0) > existing.reset_at_epoch.unwrap_or(0)
                });
            if replace {
                upsert_claude_quota_window(&mut windows, win);
            }
        }
    }
    windows
}
