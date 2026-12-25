//! Consulta de modelos disponibles y cuotas por familia en Antigravity (`agy`).

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use orchestrator_core::AgentKind;

use super::profiles::{apply_proxy_env, effective_proxy_for, env_for, run_command_output_timeout};
use super::types::{ModelTokenStat, PlanQuotaWindow};

/// Caché en memoria con singleflight (sin retener locks de caché durante subprocesos)
/// para evitar invocar `agy` en cada tick/clic cuando los datos siguen frescos.
const AGY_MODELS_TTL: Duration = Duration::from_secs(900);
const AGY_QUOTA_TTL: Duration = Duration::from_secs(45);
const AGY_QUOTA_RETRY_TTL: Duration = Duration::from_secs(120);
const AGY_CACHE_MAX_ACCOUNTS: usize = 32;

static AGY_MODELS_CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<ModelTokenStat>)>>> =
    OnceLock::new();
static AGY_QUOTA_CACHE: OnceLock<Mutex<HashMap<String, (Instant, bool, Vec<PlanQuotaWindow>)>>> =
    OnceLock::new();
static AGY_MODELS_FETCH_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static AGY_QUOTA_FETCH_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn insert_agy_models_cache(
    map: &mut HashMap<String, (Instant, Vec<ModelTokenStat>)>,
    key: String,
    list: Vec<ModelTokenStat>,
) {
    map.retain(|_, (at, cached)| at.elapsed() < AGY_MODELS_TTL && !cached.is_empty());
    map.insert(key.clone(), (Instant::now(), list));
    while map.len() > AGY_CACHE_MAX_ACCOUNTS {
        let oldest = map
            .iter()
            .filter(|(k, _)| **k != key)
            .min_by_key(|(_, (at, _))| *at)
            .map(|(k, _)| k.clone());
        if let Some(old_key) = oldest {
            map.remove(&old_key);
        } else {
            break;
        }
    }
}

fn insert_agy_quota_cache(
    map: &mut HashMap<String, (Instant, bool, Vec<PlanQuotaWindow>)>,
    key: String,
    ok: bool,
    windows: Vec<PlanQuotaWindow>,
) {
    map.retain(|_, (at, is_ok, _)| {
        let ttl = if *is_ok {
            AGY_QUOTA_TTL
        } else {
            AGY_QUOTA_RETRY_TTL
        };
        at.elapsed() < ttl
    });
    map.insert(key.clone(), (Instant::now(), ok, windows));
    while map.len() > AGY_CACHE_MAX_ACCOUNTS {
        let oldest = map
            .iter()
            .filter(|(k, _)| **k != key)
            .min_by_key(|(_, (at, _, _))| *at)
            .map(|(k, _)| k.clone());
        if let Some(old_key) = oldest {
            map.remove(&old_key);
        } else {
            break;
        }
    }
}

fn cache_key(profile: Option<&str>) -> String {
    profile.unwrap_or("default").to_string()
}

/// Invalida únicamente las cuotas en caché de Antigravity (conserva la caché de modelos de 15 min).
pub fn invalidate_agy_quota_cache() {
    if let Some(quota) = AGY_QUOTA_CACHE.get() {
        quota.lock().unwrap_or_else(|err| err.into_inner()).clear();
    }
}

/// Invalida la caché en memoria de modelos de Antigravity.
pub fn invalidate_agy_models_cache() {
    if let Some(models) = AGY_MODELS_CACHE.get() {
        models.lock().unwrap_or_else(|err| err.into_inner()).clear();
    }
}

/// Invalida tanto cuotas como modelos de Antigravity (p. ej. al iniciar/cerrar/cambiar cuenta).
pub fn invalidate_agy_all_caches() {
    invalidate_agy_quota_cache();
    invalidate_agy_models_cache();
}

pub(super) fn agy_invocation(args: &[&str]) -> (String, Vec<String>) {
    let args_vec: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let (program, args) = crate::agent_runner::resolve_executable_for_pty("agy", &args_vec);
    #[cfg(unix)]
    if program == "agy"
        && let Some(bin) = std::env::var_os("HOME")
            .map(|home| std::path::PathBuf::from(home).join(".agy/bin/agy"))
            .filter(|bin| bin.is_file())
        && !std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("agy").is_file()))
    {
        return (bin.to_string_lossy().into_owned(), args);
    }
    (program, args)
}

pub(super) fn agy_env(profile: Option<&str>, proxy: Option<&str>) -> Vec<(String, String)> {
    let mut env = env_for(AgentKind::Antigravity, profile);
    env.push(("CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS".into(), "1".into()));
    if let Some(p) = effective_proxy_for(AgentKind::Antigravity, proxy) {
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            env.push((k.into(), p.into()));
        }
        env.push(("NO_PROXY".into(), "localhost,127.0.0.1,::1".into()));
        env.push(("no_proxy".into(), "localhost,127.0.0.1,::1".into()));
    }
    env
}

pub(super) fn direct_agy_command(
    args: &[&str],
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Command {
    let (program, args) = agy_invocation(args);
    let mut cmd = crate::bridges::hidden_console_command(&program, &args);
    let path = std::env::var_os("PATH");
    if let Some(augmented) = crate::agent_runner::augment_child_path(path.as_deref(), "agy") {
        cmd.env("PATH", augmented);
    }
    cmd.envs(agy_env(profile, proxy));
    apply_proxy_env(&mut cmd, AgentKind::Antigravity, proxy);
    cmd
}

pub(super) fn read_agy_available_models(
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Vec<ModelTokenStat> {
    let key = cache_key(profile);
    let cache = AGY_MODELS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, cached)) = guard.get(&key)
            && at.elapsed() < AGY_MODELS_TTL
            && !cached.is_empty()
        {
            return cached.clone();
        }
    }

    let fetch_lock = AGY_MODELS_FETCH_LOCK.get_or_init(|| Mutex::new(()));
    let _singleflight = fetch_lock.lock().unwrap_or_else(|e| e.into_inner());
    let stale_fallback = {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, cached)) = guard.get(&key)
            && at.elapsed() < AGY_MODELS_TTL
            && !cached.is_empty()
        {
            return cached.clone();
        }
        guard.get(&key).map(|(_, v)| v.clone())
    };

    let mut cmd = direct_agy_command(&["models"], profile, proxy);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let Ok(out) = run_command_output_timeout(&mut cmd, Duration::from_secs(12)) else {
        return stale_fallback.unwrap_or_default();
    };
    let list: Vec<_> = if out.status.success() {
        let txt = orchestrator_core::AnsiParser::strip_ansi(&String::from_utf8_lossy(&out.stdout));
        crate::models::parse_agy_models_output(&txt)
            .into_iter()
            .filter(|model| !model.id.contains(':'))
            .map(|model| ModelTokenStat {
                model: model.id,
                ..Default::default()
            })
            .collect()
    } else {
        Vec::new()
    };

    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if list.is_empty() {
        guard.remove(&key);
    } else {
        insert_agy_models_cache(&mut guard, key, list.clone());
    }
    list
}

pub(super) fn parse_iso_reset_epoch(iso: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|dt| dt.timestamp())
}

fn parse_window_minutes_hint(label: &str) -> Option<u32> {
    let lower = label.trim().to_ascii_lowercase();
    if let Some(h) = lower
        .strip_suffix('h')
        .and_then(|n| n.trim().parse::<u32>().ok())
    {
        return h.checked_mul(60);
    }
    if let Some(d) = lower
        .strip_suffix('d')
        .and_then(|n| n.trim().parse::<u32>().ok())
    {
        return d.checked_mul(24 * 60);
    }
    if let Some(m) = lower
        .strip_suffix('m')
        .and_then(|n| n.trim().parse::<u32>().ok())
    {
        return (m > 0).then_some(m);
    }
    if lower.contains("five hour")
        || lower.contains("5 hour")
        || lower.contains("5-hour")
        || lower.contains("5h")
    {
        return Some(5 * 60);
    }
    if lower.contains("daily") || lower.contains("24h") || lower.contains("1d") {
        return Some(24 * 60);
    }
    if lower.contains("weekly")
        || lower.contains("7d")
        || lower.contains("7 day")
        || lower.contains("seven day")
    {
        return Some(7 * 24 * 60);
    }
    None
}

pub(super) fn format_iso_reset_local(iso: &str) -> Option<String> {
    let dt_utc = chrono::DateTime::parse_from_rfc3339(iso).ok()?;
    let dt_local: DateTime<Local> = dt_utc.with_timezone(&Local);
    Some(dt_local.format("%d/%m %H:%M").to_string())
}

fn format_reset_field(raw: &str) -> (Option<String>, Option<i64>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None);
    }
    if let Some(epoch) = parse_iso_reset_epoch(trimmed) {
        return (format_iso_reset_local(trimmed), Some(epoch));
    }
    // Text/TTY format fallback e.g. `2026-12-15 23:14 PST` -> `15/12 23:14`
    let mut parts = trimmed.split_whitespace();
    if let (Some(date), Some(time)) = (parts.next(), parts.next()) {
        let date_parts: Vec<&str> = date.split('-').collect();
        if date_parts.len() == 3 && time.contains(':') {
            return (
                Some(format!("{}/{} {}", date_parts[2], date_parts[1], time)),
                None,
            );
        }
    }
    (Some(trimmed.to_string()), None)
}

fn run_agy_usage_query(
    args: &[&str],
    profile: Option<&str>,
    proxy: Option<&str>,
    timeout: Duration,
) -> Vec<PlanQuotaWindow> {
    let mut cmd = direct_agy_command(args, profile, proxy);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    run_command_output_timeout(&mut cmd, timeout)
        .ok()
        .filter(|out| out.status.success())
        .map_or_else(Vec::new, |out| {
            parse_agy_quota(&String::from_utf8_lossy(&out.stdout))
        })
}

pub(super) fn read_agy_quota(profile: Option<&str>, proxy: Option<&str>) -> Vec<PlanQuotaWindow> {
    let key = cache_key(profile);
    let cache = AGY_QUOTA_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, ok, cached)) = guard.get(&key) {
            let ttl = if *ok { AGY_QUOTA_TTL } else { AGY_QUOTA_RETRY_TTL };
            if at.elapsed() < ttl {
                let mut copy = cached.clone();
                super::types::normalize_expired_quota_windows(
                    &mut copy,
                    chrono::Utc::now().timestamp(),
                );
                return copy;
            }
        }
    }

    let fetch_lock = AGY_QUOTA_FETCH_LOCK.get_or_init(|| Mutex::new(()));
    let _singleflight = fetch_lock.lock().unwrap_or_else(|e| e.into_inner());
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, ok, cached)) = guard.get(&key) {
            let ttl = if *ok { AGY_QUOTA_TTL } else { AGY_QUOTA_RETRY_TTL };
            if at.elapsed() < ttl {
                let mut copy = cached.clone();
                super::types::normalize_expired_quota_windows(
                    &mut copy,
                    chrono::Utc::now().timestamp(),
                );
                return copy;
            }
        }
    }

    // Subproceso ejecutado SIN retener el mutex de `AGY_QUOTA_CACHE` y con timeout acotado.
    let mut parsed =
        run_agy_usage_query(&["usage", "--json"], profile, proxy, Duration::from_secs(15));
    if parsed.is_empty() {
        // Fallback for older `agy` CLIs without the `usage` subcommand.
        parsed = run_agy_usage_query(
            &[
                "-p",
                "/usage",
                "--output-format",
                "json",
                "--print-timeout",
                "15s",
            ],
            profile,
            proxy,
            Duration::from_secs(20),
        );
    }
    if parsed.is_empty() {
        parsed = run_agy_usage_query(
            &[
                "-p",
                "/usage",
                "--output-format",
                "text",
                "--print-timeout",
                "15s",
            ],
            profile,
            proxy,
            Duration::from_secs(20),
        );
    }

    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if !parsed.is_empty() {
        super::types::normalize_expired_quota_windows(&mut parsed, chrono::Utc::now().timestamp());
        insert_agy_quota_cache(&mut guard, key, true, parsed.clone());
        return parsed;
    }
    // Si falló temporalmente pero teníamos una lectura previa, devolverla con backoff corto (15s).
    if let Some((_, _, prev)) = guard.get(&key) {
        let mut copy = prev.clone();
        super::types::normalize_expired_quota_windows(&mut copy, chrono::Utc::now().timestamp());
        insert_agy_quota_cache(&mut guard, key, false, copy.clone());
        return copy;
    }
    insert_agy_quota_cache(&mut guard, key, false, Vec::new());
    Vec::new()
}

fn parse_agy_quota_json(raw: &str) -> Option<Vec<PlanQuotaWindow>> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    let groups = val
        .get("command")
        .and_then(|c| c.get("data"))
        .and_then(|d| d.get("groups"))
        .or_else(|| val.get("data").and_then(|d| d.get("groups")))
        .or_else(|| val.get("groups"))
        .and_then(|g| g.as_array());
    if let Some(groups) = groups {
        let mut out = Vec::new();
        for group in groups {
            let Some(group_name) = group
                .get("name")
                .and_then(|s| s.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let Some(buckets) = group.get("buckets").and_then(|b| b.as_array()) else {
                continue;
            };
            for bucket in buckets {
                let Some(rem_frac) = bucket.get("remaining_fraction").and_then(|v| v.as_f64()) else {
                    continue;
                };
                if !(0.0..=1.0).contains(&rem_frac) {
                    continue;
                }
                let bucket_name = bucket
                    .get("name")
                    .and_then(|s| s.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or_else(|| bucket.get("window").and_then(|s| s.as_str()).map(str::trim))
                    .unwrap_or("Limit");
                let window_hint = bucket
                    .get("window")
                    .and_then(|s| s.as_str())
                    .unwrap_or(bucket_name);
                let reset_raw = bucket
                    .get("reset_time")
                    .or_else(|| bucket.get("resets_at"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("");
                let (reset_label, reset_at_epoch) = format_reset_field(reset_raw);
                let used_percent = (((1.0 - rem_frac) * 100.0) as f32).clamp(0.0, 100.0);
                out.push(PlanQuotaWindow {
                    label: format!("{group_name} · {bucket_name}"),
                    used_percent,
                    reset_label,
                    reset_at_epoch,
                    window_minutes: parse_window_minutes_hint(window_hint)
                        .or_else(|| parse_window_minutes_hint(bucket_name)),
                });
            }
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    // Some JSON envelopes embed the TSV table in `response`.
    if let Some(resp) = val.get("response").and_then(|s| s.as_str()) {
        let parsed = parse_agy_quota_text(resp);
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }
    None
}

fn split_agy_table_columns(line: &str) -> Vec<&str> {
    if line.contains('\t') {
        return line.split('\t').map(str::trim).collect();
    }
    // Space-aligned table fallback (TTY/ConPTY output): split on runs of 2+ spaces.
    let mut cols = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    let len = bytes.len();
    while i < len {
        while i < len && bytes[i] == b' ' {
            i += 1;
        }
        if i >= len {
            break;
        }
        let start = i;
        while i < len {
            if bytes[i] == b' ' && i + 1 < len && bytes[i + 1] == b' ' {
                break;
            }
            i += 1;
        }
        let seg = line[start..i].trim();
        if !seg.is_empty() {
            cols.push(seg);
        }
    }
    cols
}

fn parse_agy_quota_text(raw: &str) -> Vec<PlanQuotaWindow> {
    let clean = orchestrator_core::AnsiParser::strip_ansi(raw);
    clean
        .lines()
        .filter_map(|line| {
            let parts = split_agy_table_columns(line);
            if parts.len() < 3 {
                return None;
            }
            let (group, window, remaining_raw) = (parts[0], parts[1], parts[2]);
            if group.is_empty() || window.is_empty() {
                return None;
            }
            let reset = parts.get(3).copied().unwrap_or("");
            let remaining = remaining_raw
                .strip_suffix('%')?
                .trim()
                .trim_start_matches('<')
                .parse::<f32>()
                .ok()?;
            if !(0.0..=100.0).contains(&remaining) {
                return None;
            }
            let (reset_label, reset_at_epoch) = format_reset_field(reset);
            Some(PlanQuotaWindow {
                label: format!("{group} · {window}"),
                used_percent: (100.0 - remaining).clamp(0.0, 100.0),
                reset_label,
                reset_at_epoch,
                window_minutes: parse_window_minutes_hint(window),
            })
        })
        .collect()
}

pub(super) fn parse_agy_quota(raw: &str) -> Vec<PlanQuotaWindow> {
    parse_agy_quota_json(raw).unwrap_or_else(|| parse_agy_quota_text(raw))
}

/// Filtra las ventanas de cuota de Antigravity aplicables a un modelo concreto (o todas si `""`).
pub fn agy_quota_windows_for_model<'a>(
    windows: &'a [PlanQuotaWindow],
    model: &str,
) -> impl Iterator<Item = &'a PlanQuotaWindow> {
    let lower = model.trim().to_ascii_lowercase();
    let is_auto = lower.is_empty();
    let has_dedicated_argon = windows.iter().any(|w| {
        w.label
            .split_once(" · ")
            .is_some_and(|(g, _)| g.to_ascii_lowercase().contains("argon"))
    });
    let is_argon =
        lower.starts_with("gemini-4-argon") || lower.contains("argon") || lower.contains("g1-pro");
    let is_gemini = (lower.starts_with("gemini-") || lower.contains("orchestrator"))
        && (!is_argon || !has_dedicated_argon);
    let is_claude_or_gpt = lower.starts_with("claude-")
        || lower.starts_with("gpt-")
        || lower.contains("opus")
        || lower.contains("sonnet")
        || lower.contains("haiku");
    windows.iter().filter(move |window| {
        let Some((group, _)) = window.label.split_once(" · ") else {
            return false;
        };
        if is_auto {
            return true;
        }
        let g = group.to_ascii_lowercase();
        if g.contains("argon") {
            is_argon
        } else if g.contains("gemini") {
            is_gemini
        } else if g.contains("claude") || g.contains("gpt") {
            is_claude_or_gpt
        } else {
            false
        }
    })
}

/// Calcula el porcentaje de cuota restante (`0..=100`) para un modelo de Antigravity.
/// Para modelos concretos devuelve el mínimo entre sus ventanas; para `""` (Auto) devuelve
/// el mejor cuello de botella entre grupos disponibles.
pub fn agy_quota_remaining_for_model(windows: &[PlanQuotaWindow], model: &str) -> Option<f32> {
    let trimmed = model.trim();
    if !trimmed.is_empty() {
        return agy_quota_windows_for_model(windows, trimmed)
            .map(|w| (100.0 - w.used_percent).clamp(0.0, 100.0))
            .reduce(f32::min);
    }
    let mut group_mins: std::collections::HashMap<&str, f32> = std::collections::HashMap::new();
    for w in windows {
        let group = w
            .label
            .split_once(" · ")
            .map_or(w.label.as_str(), |(g, _)| g);
        let rem = (100.0 - w.used_percent).clamp(0.0, 100.0);
        group_mins
            .entry(group)
            .and_modify(|prev| *prev = prev.min(rem))
            .or_insert(rem);
    }
    group_mins.into_values().reduce(f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalidating_agy_quota_preserves_models_until_full_invalidation() {
        let key = "invalidate-agy-cache-test";
        let quota = AGY_QUOTA_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let models = AGY_MODELS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        quota
            .lock()
            .unwrap()
            .insert(key.into(), (Instant::now(), true, Vec::new()));
        models
            .lock()
            .unwrap()
            .insert(key.into(), (Instant::now(), vec![ModelTokenStat::default()]));

        invalidate_agy_quota_cache();

        assert!(!quota.lock().unwrap().contains_key(key));
        assert!(models.lock().unwrap().contains_key(key));

        invalidate_agy_all_caches();
        assert!(!models.lock().unwrap().contains_key(key));
    }

    #[test]
    fn agy_caches_prune_expired_entries_and_enforce_account_cap() {
        let mut models = HashMap::new();
        if let Some(stale) = Instant::now().checked_sub(AGY_MODELS_TTL + Duration::from_secs(5)) {
            models.insert("stale-acct".into(), (stale, vec![ModelTokenStat::default()]));
        }
        for i in 0..(AGY_CACHE_MAX_ACCOUNTS + 10) {
            insert_agy_models_cache(
                &mut models,
                format!("acct-{i}"),
                vec![ModelTokenStat {
                    model: format!("m-{i}"),
                    ..Default::default()
                }],
            );
        }
        assert!(!models.contains_key("stale-acct"));
        assert!(models.len() <= AGY_CACHE_MAX_ACCOUNTS);
        assert!(models.contains_key(&format!("acct-{}", AGY_CACHE_MAX_ACCOUNTS + 9)));

        let mut quota = HashMap::new();
        if let Some(stale) = Instant::now().checked_sub(AGY_QUOTA_TTL + Duration::from_secs(5)) {
            quota.insert("stale-quota".into(), (stale, true, Vec::new()));
        }
        for i in 0..(AGY_CACHE_MAX_ACCOUNTS + 10) {
            insert_agy_quota_cache(&mut quota, format!("acct-{i}"), true, Vec::new());
        }
        assert!(!quota.contains_key("stale-quota"));
        assert!(quota.len() <= AGY_CACHE_MAX_ACCOUNTS);
        assert!(quota.contains_key(&format!("acct-{}", AGY_CACHE_MAX_ACCOUNTS + 9)));
    }
}
