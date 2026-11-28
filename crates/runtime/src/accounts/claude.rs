//! Lectura de metadatos locales, uso reciente por modelo y cuotas OAuth de Claude Code.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use orchestrator_core::AgentKind;

use super::agy::{format_iso_reset_local, parse_iso_reset_epoch};
use super::codex::collect_recent_jsonl;
use super::profiles::profile_dir;
use super::types::{ModelTokenStat, PlanQuotaWindow};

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

/// Parsea el JSON de uso OAuth devuelto por `https://api.anthropic.com/api/oauth/usage`.
pub fn parse_claude_oauth_usage_json(raw: &str) -> Option<Vec<PlanQuotaWindow>> {
    let v: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
    let mut windows = Vec::new();
    for (key, label, window_minutes) in [
        ("five_hour", "Ventana 5h", 5 * 60),
        ("seven_day", "Límite 7d", 7 * 24 * 60),
        ("seven_day_sonnet", "Sonnet 7d", 7 * 24 * 60),
        ("seven_day_opus", "Opus 7d", 7 * 24 * 60),
    ] {
        let Some(obj) = v.get(key) else {
            continue;
        };
        if obj.is_null() {
            continue;
        }
        let Some(util) = obj.get("utilization").and_then(|x| x.as_f64()) else {
            continue;
        };
        let reset_iso = obj.get("resets_at").and_then(|s| s.as_str());
        let reset_label = reset_iso.and_then(format_iso_reset_local);
        let reset_at_epoch = reset_iso.and_then(parse_iso_reset_epoch);
        windows.push(PlanQuotaWindow {
            label: label.to_string(),
            used_percent: (util as f32).clamp(0.0, 100.0),
            reset_label,
            reset_at_epoch,
            window_minutes: Some(window_minutes),
        });
    }
    (!windows.is_empty()).then_some(windows)
}

#[cfg(target_os = "macos")]
fn read_claude_keychain_oauth_token() -> Option<String> {
    let out = std::process::Command::new("security")
        .args(["find-generic-password", "-s", "Claude Code-credentials", "-w"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
    v.get("claudeAiOauth")
        .and_then(|o| o.get("accessToken"))
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

pub(super) fn read_claude_oauth_quota(
    claude_home: &Path,
    proxy: Option<&str>,
) -> Vec<PlanQuotaWindow> {
    let cred_candidates = [
        claude_home.join(".credentials.json"),
        claude_home.join(".claude").join(".credentials.json"),
    ];
    let mut token = None;
    for p in cred_candidates {
        if let Ok(raw) = std::fs::read_to_string(&p)
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
            && let Some(t) = v
                .get("claudeAiOauth")
                .and_then(|o| o.get("accessToken"))
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
        {
            token = Some(t.to_string());
            break;
        }
    }
    #[cfg(target_os = "macos")]
    if token.is_none() {
        token = read_claude_keychain_oauth_token();
    }
    let Some(tok) = token else {
        return Vec::new();
    };

    let auth = format!("Authorization: Bearer {tok}");
    let bearer = auth.strip_prefix("Authorization: ").unwrap_or(&auth);
    let Ok(raw) = crate::http_client::get_text(
        "https://api.anthropic.com/api/oauth/usage",
        &[
            ("Authorization", bearer),
            ("anthropic-beta", "oauth-2025-04-20"),
            ("User-Agent", "claude-code/2.1.326"),
        ],
        4,
        128 * 1024,
        false,
        proxy,
    ) else {
        return Vec::new();
    };
    parse_claude_oauth_usage_json(&raw).unwrap_or_default()
}
