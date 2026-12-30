//! Lectura de metadatos locales y uso reciente por modelo de Claude Code (`~/.claude`).
// cockpit-size: Claude credentials, JSONL incremental caches, quota parsers, and cross-process probe locks share private types and helpers.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Seek, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike, Local, NaiveDateTime, TimeZone, Utc};
use orchestrator_core::AgentKind;

use super::codex::collect_recent_jsonl_with_meta;
use super::profiles::{effective_proxy_for, profile_dir, run_hidden_claude_usage};
use super::types::{ModelTokenStat, PlanQuotaWindow, normalize_expired_quota_windows};
use crate::skills::app_data_dir;

/// Estado local leído de `.credentials.json` sin exponer ni registrar secretos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaudeCredentialsState {
    pub exists: bool,
    pub has_access_token: bool,
    pub has_refresh_token: bool,
    /// Marca UTC en segundos cuando caduca `accessToken`.
    pub expires_at: Option<i64>,
    /// Marca UTC en segundos cuando caduca `refreshToken`.
    pub refresh_token_expires_at: Option<i64>,
    pub subscription_type: Option<String>,
}

impl ClaudeCredentialsState {
    /// Verdadero si `accessToken` existe y aún no caducó (margen de 30 s).
    pub fn access_token_valid_at(&self, now_utc: i64) -> bool {
        self.has_access_token && self.expires_at.is_none_or(|exp| exp > now_utc + 30)
    }

    /// Verdadero si falta `accessToken` o ya expiró en `now_utc`.
    pub fn access_token_expired_at(&self, now_utc: i64) -> bool {
        !self.has_access_token || self.expires_at.is_some_and(|exp| exp <= now_utc)
    }

    /// Verdadero si `refreshToken` existe y no ha caducado en `now_utc`.
    pub fn refresh_token_valid_at(&self, now_utc: i64) -> bool {
        self.has_refresh_token
            && self
                .refresh_token_expires_at
                .is_none_or(|exp| exp > now_utc)
    }
}

fn parse_epoch_secs(val: &serde_json::Value) -> Option<i64> {
    if let Some(n) = val.as_i64() {
        return Some(if n > 10_000_000_000 { n / 1_000 } else { n });
    }
    if let Some(f) = val.as_f64()
        && f.is_finite()
        && f > 0.0
    {
        let n = f as i64;
        return Some(if n > 10_000_000_000 { n / 1_000 } else { n });
    }
    val.as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s.trim()).ok())
        .map(|dt| dt.timestamp())
}

fn format_claude_subscription_label(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pro" | "claude_pro" => "Claude Pro".to_string(),
        "max" | "claude_max" => "Claude Max".to_string(),
        "team" | "claude_team" => "Claude Team".to_string(),
        "enterprise" | "claude_enterprise" => "Claude Enterprise".to_string(),
        other => other.replace('_', " "),
    }
}

/// Lee `.credentials.json` localmente (0 ms I/O, sin lanzar subprocesos ni registrar secretos).
pub fn read_claude_credentials_state(base_dir: &Path) -> ClaudeCredentialsState {
    let candidates = [
        base_dir.join(".credentials.json"),
        base_dir.join(".claude").join(".credentials.json"),
    ];
    for path in candidates {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}'))
        else {
            continue;
        };
        let oauth = v.get("claudeAiOauth").unwrap_or(&v);
        let has_access_token = oauth
            .get("accessToken")
            .or_else(|| oauth.get("access_token"))
            .and_then(|s| s.as_str())
            .is_some_and(|s| !s.trim().is_empty());
        let has_refresh_token = oauth
            .get("refreshToken")
            .or_else(|| oauth.get("refresh_token"))
            .and_then(|s| s.as_str())
            .is_some_and(|s| !s.trim().is_empty());
        let expires_at = oauth
            .get("expiresAt")
            .or_else(|| oauth.get("expires_at"))
            .and_then(parse_epoch_secs);
        let refresh_token_expires_at = oauth
            .get("refreshTokenExpiresAt")
            .or_else(|| oauth.get("refresh_token_expires_at"))
            .and_then(parse_epoch_secs);
        let subscription_type = oauth
            .get("subscriptionType")
            .or_else(|| oauth.get("subscription_type"))
            .and_then(|s| s.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(format_claude_subscription_label);
        if has_access_token
            || has_refresh_token
            || expires_at.is_some()
            || refresh_token_expires_at.is_some()
            || v.get("claudeAiOauth").is_some()
        {
            return ClaudeCredentialsState {
                exists: true,
                has_access_token,
                has_refresh_token,
                expires_at,
                refresh_token_expires_at,
                subscription_type,
            };
        }
    }
    ClaudeCredentialsState::default()
}

pub(super) fn claude_home_dir(profile: Option<&str>) -> Option<PathBuf> {
    if let Some(name) = profile {
        return Some(profile_dir(AgentKind::ClaudeCode, name));
    }
    if let Some(cfg_dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(cfg_dir));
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

#[derive(Clone)]
struct ClaudeJsonlMsgStat {
    msg_id: Option<String>,
    label: String,
    input: u64,
    output: u64,
    cache: u64,
}

const CLAUDE_JSONL_CACHE_MAX: usize = 64;
/// `(mtime_nanos, file_len, committed_byte_offset, entries)`
static CLAUDE_JSONL_CACHE: OnceLock<
    Mutex<HashMap<PathBuf, (u128, u64, u64, Vec<ClaudeJsonlMsgStat>)>>,
> = OnceLock::new();

fn parse_claude_project_jsonl_from(
    path: &Path,
    start_offset: u64,
    existing: Option<&[ClaudeJsonlMsgStat]>,
) -> (u64, Vec<ClaudeJsonlMsgStat>) {
    let Ok(mut file) = File::open(path) else {
        return (0, Vec::new());
    };
    if start_offset > 0 && file.seek(SeekFrom::Start(start_offset)).is_err() {
        return parse_claude_project_jsonl_from(path, 0, None);
    }
    let mut by_id: HashMap<String, (String, u64, u64, u64)> = HashMap::new();
    let mut anon: Vec<ClaudeJsonlMsgStat> = Vec::new();
    if start_offset > 0
        && let Some(prev) = existing
    {
        for stat in prev {
            if let Some(ref id) = stat.msg_id {
                by_id.insert(
                    id.clone(),
                    (stat.label.clone(), stat.input, stat.output, stat.cache),
                );
            } else {
                anon.push(stat.clone());
            }
        }
    }

    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let mut committed_offset = start_offset;
    loop {
        line.clear();
        let Ok(n) = reader.read_line(&mut line) else {
            break;
        };
        if n == 0 {
            break;
        }
        if line.ends_with('\n') {
            committed_offset += n as u64;
        }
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
        if let Some(id) = msg
            .get("id")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
        {
            let replace = by_id.get(id).is_none_or(|prev| {
                out >= prev.2 && (inp + out + cache) >= (prev.1 + prev.2 + prev.3)
            });
            if replace {
                by_id.insert(id.to_string(), (label, inp, out, cache));
            }
        } else {
            anon.push(ClaudeJsonlMsgStat {
                msg_id: None,
                label,
                input: inp,
                output: out,
                cache,
            });
        }
    }

    let mut out = Vec::with_capacity(by_id.len() + anon.len());
    for (id, (label, input, output, cache)) in by_id {
        out.push(ClaudeJsonlMsgStat {
            msg_id: Some(id),
            label,
            input,
            output,
            cache,
        });
    }
    out.extend(anon);
    (committed_offset, out)
}

fn read_claude_project_jsonl_cached(
    path: &Path,
    mtime_nanos: u128,
    len: u64,
) -> Vec<ClaudeJsonlMsgStat> {
    let cache = CLAUDE_JSONL_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let incremental_seed: Option<(u64, Vec<ClaudeJsonlMsgStat>)> = {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_mtime, cached_len, committed_offset, entries)) = guard.get(path) {
            if *cached_mtime == mtime_nanos && *cached_len == len {
                return entries.clone();
            }
            if len > *cached_len && *cached_len > 0 && *committed_offset == *cached_len {
                Some((*committed_offset, entries.clone()))
            } else {
                None
            }
        } else {
            None
        }
    };
    let (committed_offset, parsed) = match incremental_seed {
        Some((offset, prev)) => parse_claude_project_jsonl_from(path, offset, Some(&prev)),
        None => parse_claude_project_jsonl_from(path, 0, None),
    };
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= CLAUDE_JSONL_CACHE_MAX && !guard.contains_key(path) {
        if let Some(oldest_key) = guard
            .iter()
            .min_by_key(|(_, (ts, _, _, _))| *ts)
            .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest_key);
        }
    }
    guard.insert(
        path.to_path_buf(),
        (mtime_nanos, len, committed_offset, parsed.clone()),
    );
    parsed
}

pub(super) fn read_claude_recent_model_usage(claude_home: &Path) -> Vec<ModelTokenStat> {
    let projects_dir = if claude_home.join(".claude").join("projects").is_dir() {
        claude_home.join(".claude").join("projects")
    } else {
        claude_home.join("projects")
    };
    let mut files = Vec::new();
    collect_recent_jsonl_with_meta(&projects_dir, &mut files);
    files.sort_by(|a, b| b.0.cmp(&a.0));

    // Deduplicar por `message.id` para no contar varias veces chunks del mismo streaming.
    let mut seen_msgs: HashMap<String, (String, u64, u64, u64)> = HashMap::new();
    let mut synth_idx = 0usize;
    for (mtime_nanos, len, path) in files.into_iter().take(12) {
        for stat in read_claude_project_jsonl_cached(&path, mtime_nanos, len) {
            let msg_key = stat.msg_id.unwrap_or_else(|| {
                synth_idx += 1;
                format!("_line_{synth_idx}")
            });
            let replace = seen_msgs.get(&msg_key).is_none_or(|prev| {
                stat.output >= prev.2
                    && (stat.input + stat.output + stat.cache) >= (prev.1 + prev.2 + prev.3)
            });
            if replace {
                seen_msgs.insert(msg_key, (stat.label, stat.input, stat.output, stat.cache));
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
    if let Ok(raw) = serde_json::to_string_pretty(map) {
        let _ = crate::workspace_state::atomic_write_bytes(path, raw.as_bytes());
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

static CLAUDE_RATE_LIMIT_JSONL_CACHE: OnceLock<
    Mutex<HashMap<PathBuf, (u128, u64, Vec<PlanQuotaWindow>)>>,
> = OnceLock::new();

fn parse_claude_rate_limit_jsonl(path: &Path) -> Vec<PlanQuotaWindow> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut windows = Vec::new();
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
        if let Some(win) = parse_claude_rate_limit_info(info, 0)
            && !windows.iter().any(|w: &PlanQuotaWindow| w.label == win.label)
        {
            upsert_claude_quota_window(&mut windows, win);
            if windows.len() >= 4 {
                break;
            }
        }
    }
    windows
}

fn read_claude_rate_limit_jsonl_cached(
    path: &Path,
    mtime_nanos: u128,
    len: u64,
) -> Vec<PlanQuotaWindow> {
    let cache = CLAUDE_RATE_LIMIT_JSONL_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_mtime, cached_len, entries)) = guard.get(path)
            && *cached_mtime == mtime_nanos
            && *cached_len == len
        {
            return entries.clone();
        }
    }
    let parsed = parse_claude_rate_limit_jsonl(path);
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= CLAUDE_JSONL_CACHE_MAX && !guard.contains_key(path) {
        if let Some(oldest_key) = guard
            .iter()
            .min_by_key(|(_, (ts, _, _))| *ts)
            .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest_key);
        }
    }
    guard.insert(path.to_path_buf(), (mtime_nanos, len, parsed.clone()));
    parsed
}

fn read_claude_jsonl_rate_limits(claude_home: &Path, now_utc: i64) -> Vec<PlanQuotaWindow> {
    let projects_dir = if claude_home.join(".claude").join("projects").is_dir() {
        claude_home.join(".claude").join("projects")
    } else {
        claude_home.join("projects")
    };
    let mut files = Vec::new();
    collect_recent_jsonl_with_meta(&projects_dir, &mut files);
    files.sort_by(|a, b| b.0.cmp(&a.0));

    let mut windows = Vec::new();
    for (mtime_nanos, len, path) in files.into_iter().take(12) {
        for mut win in read_claude_rate_limit_jsonl_cached(&path, mtime_nanos, len) {
            normalize_expired_quota_windows(std::slice::from_mut(&mut win), now_utc);
            if !windows.iter().any(|w: &PlanQuotaWindow| w.label == win.label) {
                upsert_claude_quota_window(&mut windows, win);
            }
        }
        if windows.len() >= 4 {
            break;
        }
    }
    windows
}

fn parse_claude_usage_reset(raw: &str, now: DateTime<Local>) -> Option<i64> {
    // "Dec 22, 2:50am (America/Caracas)" o "Dec 27, 1pm (…)", siempre en hora local.
    let clean = raw.split(" (").next()?.trim();
    let (date, time) = match clean.rsplit_once([',', ' ']) {
        Some((date, time)) => (date.trim().trim_end_matches([',', 'a', 't']).trim(), time.trim()),
        None => ("", clean),
    };
    let split = time.len().checked_sub(2)?;
    let (clock, meridiem) = (time.get(..split)?, time.get(split..)?);
    let clock = if clock.contains(':') {
        clock.to_string()
    } else {
        format!("{clock}:00")
    };
    let time = chrono::NaiveTime::parse_from_str(&format!("{clock}{meridiem}"), "%I:%M%P").ok()?;
    let today = now.date_naive();
    let date = if date.is_empty() {
        today
    } else {
        chrono::NaiveDate::parse_from_str(&format!("{} {date}", today.year()), "%Y %b %d").ok()?
    };
    let mut reset = Local.from_local_datetime(&date.and_time(time)).earliest()?;
    if reset < now - chrono::Duration::days(1) {
        reset = Local
            .from_local_datetime(&date.with_year(today.year() + 1)?.and_time(time))
            .earliest()?;
    } else if raw.split(',').count() == 1 && reset < now {
        reset += chrono::Duration::days(1);
    }
    Some(reset.timestamp())
}

/// Parsea la salida de `claude -p "/usage"` (`Current session: 74% used · … · resets …`).
pub(super) fn parse_claude_usage_report(report: &str, now: DateTime<Local>) -> Vec<PlanQuotaWindow> {
    let mut windows = Vec::new();
    for line in report.lines() {
        let Some((head, rest)) = line.trim().split_once(": ") else {
            continue;
        };
        let (label, minutes) = match head {
            "Current session" => ("Ventana 5h", 300),
            "Current week (all models)" => ("Límite 7d", 10_080),
            h if h.starts_with("Current week (Sonnet") => ("Sonnet 7d", 10_080),
            h if h.starts_with("Current week (Opus") => ("Opus 7d", 10_080),
            _ => continue,
        };
        let Some(used) = rest
            .split_once("% used")
            .and_then(|(pct, _)| pct.trim().parse::<f32>().ok())
        else {
            continue;
        };
        let reset_epoch = rest
            .split_once("resets ")
            .and_then(|(_, raw)| parse_claude_usage_reset(raw, now));
        upsert_claude_quota_window(
            &mut windows,
            PlanQuotaWindow {
                label: label.to_string(),
                used_percent: used.clamp(0.0, 100.0),
                reset_label: reset_epoch.and_then(format_claude_reset_epoch),
                reset_at_epoch: reset_epoch,
                window_minutes: Some(minutes),
            },
        );
    }
    windows
}

const CLAUDE_USAGE_PROBE_TTL: Duration = Duration::from_secs(300);
const CLAUDE_USAGE_ERROR_BACKOFF: Duration = Duration::from_secs(45);
const CLAUDE_LOCK_STALE_SECS: u64 = 60;

#[derive(Debug, Clone, Default)]
pub(super) struct ClaudeUsageFetchOutcome {
    pub windows: Vec<PlanQuotaWindow>,
    pub probe_error: Option<String>,
    pub proxy_error: bool,
    pub auth_error: bool,
    pub transient: bool,
    #[allow(dead_code)]
    pub skipped: bool,
}

#[derive(Clone)]
struct ClaudeUsageProbeCacheEntry {
    fetched_at: Instant,
    proxy_key: Option<String>,
    ok: bool,
    outcome: ClaudeUsageFetchOutcome,
}

static CLAUDE_USAGE_PROBE_CACHE: OnceLock<Mutex<HashMap<String, ClaudeUsageProbeCacheEntry>>> =
    OnceLock::new();

pub(super) fn invalidate_claude_usage_probe_cache(profile: Option<&str>) {
    let key = claude_profile_key(profile);
    if let Some(cache) = CLAUDE_USAGE_PROBE_CACHE.get() {
        cache.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
    }
    if !cfg!(test) {
        let _ = std::fs::remove_file(claude_probe_stamp_path(profile));
    }
}

fn safe_probe_profile_slug(profile: Option<&str>) -> String {
    let raw = profile.unwrap_or("default");
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "default".to_string()
    } else {
        clean
    }
}

fn claude_probe_stamp_path(profile: Option<&str>) -> PathBuf {
    app_data_dir()
        .join("locks")
        .join(format!("claude_probe_{}.stamp", safe_probe_profile_slug(profile)))
}

fn read_cross_process_stamp_fresh(profile: Option<&str>, now_utc: i64) -> bool {
    if cfg!(test) {
        return false;
    }
    let Ok(raw) = std::fs::read_to_string(claude_probe_stamp_path(profile)) else {
        return false;
    };
    let Ok(ts) = raw.trim().parse::<i64>() else {
        return false;
    };
    now_utc >= ts && (now_utc - ts) < CLAUDE_USAGE_PROBE_TTL.as_secs() as i64
}

fn write_cross_process_stamp(profile: Option<&str>, now_utc: i64) {
    if cfg!(test) {
        return;
    }
    let path = claude_probe_stamp_path(profile);
    let _ = crate::workspace_state::atomic_write_bytes(&path, now_utc.to_string().as_bytes());
}

/// Bloqueo entre procesos (`app_data_dir()/locks/claude_probe_<profile>.lock`) que serializa
/// sondas de Claude para evitar carreras sobre `.oauth_refresh.lock` entre UI y `cockpit-mcp`.
pub(super) struct ClaudeProbeLockGuard {
    path: PathBuf,
}

impl Drop for ClaudeProbeLockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn lock_file_is_stale(path: &Path, stale_after: Duration) -> bool {
    if let Ok(meta) = std::fs::metadata(path)
        && let Ok(modified) = meta.modified()
        && let Ok(elapsed) = modified.elapsed()
        && elapsed >= stale_after
    {
        return true;
    }
    if let Ok(raw) = std::fs::read_to_string(path)
        && let Some(ts_line) = raw.lines().find_map(|l| l.strip_prefix("ts="))
        && let Ok(ts) = ts_line.trim().parse::<i64>()
    {
        let now = Utc::now().timestamp();
        if now.saturating_sub(ts) >= stale_after.as_secs() as i64 {
            return true;
        }
    }
    false
}

pub(super) fn acquire_claude_probe_lock_in(
    locks_dir: &Path,
    profile: Option<&str>,
    max_wait: Duration,
    stale_after: Duration,
) -> Option<ClaudeProbeLockGuard> {
    let _ = std::fs::create_dir_all(locks_dir);
    let lock_path = locks_dir.join(format!("claude_probe_{}.lock", safe_probe_profile_slug(profile)));
    let deadline = Instant::now() + max_wait;
    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(mut f) => {
                let _ = writeln!(f, "pid={}\nts={}", std::process::id(), Utc::now().timestamp());
                return Some(ClaudeProbeLockGuard { path: lock_path });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if lock_file_is_stale(&lock_path, stale_after) {
                    let _ = std::fs::remove_file(&lock_path);
                    continue;
                }
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return None,
        }
    }
}

pub(super) fn acquire_claude_probe_lock(profile: Option<&str>) -> Option<ClaudeProbeLockGuard> {
    acquire_claude_probe_lock_in(
        &app_data_dir().join("locks"),
        profile,
        Duration::from_secs(10),
        Duration::from_secs(CLAUDE_LOCK_STALE_SECS),
    )
}

/// Clasifica un error de sonda CLI en `(transient, proxy_error, auth_error)`.
pub(super) fn classify_probe_error(err: &str) -> (bool, bool, bool) {
    let low = err.to_ascii_lowercase();
    let proxy_error = [
        "err_proxy",
        "proxy",
        "econnrefused",
        "127.0.0.1:18080",
        "127.0.0.1:18081",
        "tunnel",
        "socket hang up",
        "econnreset",
        "etimedout",
        "enotfound",
        "network error",
        "connection refused",
        "connection reset",
    ]
    .iter()
    .any(|m| low.contains(m));
    let hard_auth_error = [
        "invalid_grant",
        "session expired",
        "refresh token expired",
        "not logged in",
        "logged out",
        "unauthenticated",
        "unauthorized",
        "failed to authenticate",
        "login required",
        "re-authenticate",
        "401",
    ]
    .iter()
    .any(|m| low.contains(m));
    let timeout_or_busy = [
        "timed out",
        "timeout",
        "temporarily",
        "overloaded",
        "502",
        "503",
        "504",
        "429",
        "locked",
    ]
    .iter()
    .any(|m| low.contains(m));
    let transient = (proxy_error || timeout_or_busy) && !hard_auth_error;
    (transient, proxy_error, hard_auth_error)
}

/// Determina si debe omitirse la sonda `claude -p "/usage"` para evitar rotaciones o errores en frío.
pub(super) fn should_skip_claude_usage_probe(
    creds: &ClaudeCredentialsState,
    now_utc: i64,
    status_confirmed_logged_in: bool,
    effective_proxy: Option<&str>,
) -> bool {
    if !status_confirmed_logged_in {
        return true;
    }
    if creds.exists && creds.access_token_expired_at(now_utc) {
        if !creds.refresh_token_valid_at(now_utc) {
            return true;
        }
        if effective_proxy.is_none() {
            return true;
        }
    }
    false
}

/// Consulta la cuota real al CLI (`/usage` es local: no gasta tokens) bajo bloqueo entre procesos,
/// TTL de 5 minutos, `--strict-mcp-config`, timeout de 30s y errores visibles.
pub(super) fn fetch_claude_usage_windows_locked(
    profile: Option<&str>,
    proxy: Option<&str>,
    creds: &ClaudeCredentialsState,
    status_confirmed_logged_in: bool,
    _lock: &ClaudeProbeLockGuard,
) -> ClaudeUsageFetchOutcome {
    let key = claude_profile_key(profile);
    let eff_proxy = effective_proxy_for(AgentKind::ClaudeCode, proxy);
    let proxy_key = eff_proxy.map(str::to_string);
    let now_utc = Utc::now().timestamp();

    let cache = CLAUDE_USAGE_PROBE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.get(&key) {
            let ttl = if entry.ok {
                CLAUDE_USAGE_PROBE_TTL
            } else {
                CLAUDE_USAGE_ERROR_BACKOFF
            };
            if entry.fetched_at.elapsed() < ttl && (entry.ok || entry.proxy_key == proxy_key) {
                let mut outcome = entry.outcome.clone();
                normalize_expired_quota_windows(&mut outcome.windows, now_utc);
                return outcome;
            }
        }
    }

    if read_cross_process_stamp_fresh(profile, now_utc) {
        let mut disk_windows = load_claude_quota_cache_from(&claude_quota_cache_path())
            .remove(&key)
            .unwrap_or_default();
        normalize_expired_quota_windows(&mut disk_windows, now_utc);
        if !disk_windows.is_empty() {
            let outcome = ClaudeUsageFetchOutcome {
                windows: disk_windows,
                ..Default::default()
            };
            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                key,
                ClaudeUsageProbeCacheEntry {
                    fetched_at: Instant::now(),
                    proxy_key,
                    ok: true,
                    outcome: outcome.clone(),
                },
            );
            return outcome;
        }
    }

    if should_skip_claude_usage_probe(creds, now_utc, status_confirmed_logged_in, eff_proxy) {
        return ClaudeUsageFetchOutcome {
            skipped: true,
            ..Default::default()
        };
    }

    let raw = match run_hidden_claude_usage(profile, proxy) {
        Ok(raw) => raw,
        Err(err) => {
            let (transient, proxy_error, auth_error) = classify_probe_error(&err);
            let outcome = ClaudeUsageFetchOutcome {
                windows: Vec::new(),
                probe_error: Some(err),
                proxy_error,
                auth_error,
                transient,
                skipped: false,
            };
            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                key,
                ClaudeUsageProbeCacheEntry {
                    fetched_at: Instant::now(),
                    proxy_key,
                    ok: false,
                    outcome: outcome.clone(),
                },
            );
            return outcome;
        }
    };

    let parsed_json = serde_json::from_str::<serde_json::Value>(raw.trim()).ok();
    if let Some(ref v) = parsed_json
        && v.get("is_error").and_then(|b| b.as_bool()) == Some(true)
    {
        let err = v
            .get("result")
            .and_then(|s| s.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Error en consulta /usage de Claude")
            .to_string();
        let (transient, proxy_error, auth_error) = classify_probe_error(&err);
        let outcome = ClaudeUsageFetchOutcome {
            windows: Vec::new(),
            probe_error: Some(err),
            proxy_error,
            auth_error,
            transient,
            skipped: false,
        };
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            key,
            ClaudeUsageProbeCacheEntry {
                fetched_at: Instant::now(),
                proxy_key,
                ok: false,
                outcome: outcome.clone(),
            },
        );
        return outcome;
    }

    let report_opt = parsed_json
        .as_ref()
        .and_then(|v| v.get("result")?.as_str().map(str::to_string));

    if let Some(report) = report_opt {
        let mut windows = parse_claude_usage_report(&report, Local::now());
        if !windows.is_empty() {
            normalize_expired_quota_windows(&mut windows, now_utc);
            let path = claude_quota_cache_path();
            let mut disk_cache = load_claude_quota_cache_from(&path);
            disk_cache.insert(key.clone(), windows.clone());
            save_claude_quota_cache_to(&path, &disk_cache);
            write_cross_process_stamp(profile, now_utc);
            let outcome = ClaudeUsageFetchOutcome {
                windows,
                ..Default::default()
            };
            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                key,
                ClaudeUsageProbeCacheEntry {
                    fetched_at: Instant::now(),
                    proxy_key,
                    ok: true,
                    outcome: outcome.clone(),
                },
            );
            return outcome;
        }
        let (transient, proxy_error, auth_error) = classify_probe_error(&report);
        if proxy_error || auth_error || transient {
            let snippet = report
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("Error en /usage de Claude")
                .to_string();
            let outcome = ClaudeUsageFetchOutcome {
                windows: Vec::new(),
                probe_error: Some(snippet),
                proxy_error,
                auth_error,
                transient,
                skipped: false,
            };
            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                key,
                ClaudeUsageProbeCacheEntry {
                    fetched_at: Instant::now(),
                    proxy_key,
                    ok: false,
                    outcome: outcome.clone(),
                },
            );
            return outcome;
        }
    } else if !raw.trim().is_empty() {
        let snippet = raw
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("Respuesta inesperada de Claude /usage")
            .to_string();
        let (transient, proxy_error, auth_error) = classify_probe_error(&snippet);
        let outcome = ClaudeUsageFetchOutcome {
            windows: Vec::new(),
            probe_error: Some(snippet),
            proxy_error,
            auth_error,
            transient,
            skipped: false,
        };
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            key,
            ClaudeUsageProbeCacheEntry {
                fetched_at: Instant::now(),
                proxy_key,
                ok: false,
                outcome: outcome.clone(),
            },
        );
        return outcome;
    }

    ClaudeUsageFetchOutcome::default()
}

/// Consulta la cuota real al CLI (`/usage`) adquiriendo bloqueo entre procesos y respetando TTL 5m.
#[allow(dead_code)]
pub(super) fn fetch_claude_usage_windows(
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Vec<PlanQuotaWindow> {
    let Some(lock) = acquire_claude_probe_lock(profile) else {
        return Vec::new();
    };
    let creds = claude_home_dir(profile)
        .as_deref()
        .map(read_claude_credentials_state)
        .unwrap_or_default();
    fetch_claude_usage_windows_locked(profile, proxy, &creds, true, &lock).windows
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
