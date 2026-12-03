//! Almacén persistente de benchmarks empíricos (`benchmarks.json`), clasificación de costo y líneas base.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::Utc;
use orchestrator_core::AgentKind;

use crate::skills::app_data_dir;

use super::types::{BenchmarkStore, CostTier, ModelBenchmarkEntry, TaskClass};

pub fn benchmarks_path() -> PathBuf {
    app_data_dir().join("benchmarks.json")
}

pub fn model_key(kind: AgentKind, model_id: &str) -> String {
    format!("{}:{}", kind.executable_name(), model_id.to_ascii_lowercase())
}

pub fn classify_cost_tier(kind: AgentKind, model_id: &str, is_free_hint: bool) -> CostTier {
    let lower = model_id.to_ascii_lowercase();
    if kind == AgentKind::OpenCode {
        if lower.starts_with("opencode-go/") {
            return CostTier::GoInactive;
        }
        if lower.starts_with("google/") {
            return if is_free_hint && crate::models::google_free_model(&lower) {
                CostTier::Free
            } else {
                CostTier::UnverifiedApi
            };
        }
        if [
            "cerebras/",
            "nvidia/",
            "mistral/",
            "sambanova/",
            "github-models/",
            "cloudflare/",
            "vercel/",
        ]
        .iter()
        .any(|provider| lower.starts_with(provider))
        {
            return CostTier::UnverifiedApi;
        }
        if let Some(model) = lower.strip_prefix("github-copilot/") {
            return if matches!(model, "gpt-5-mini" | "gpt-4.1" | "gpt-5.4-nano" | "gpt-4o") {
                CostTier::Free
            } else {
                CostTier::UnverifiedApi
            };
        }
        if is_free_hint
            || lower.starts_with("opencode/")
            || lower.ends_with(":free")
            || lower.ends_with("-free")
            || lower.starts_with("openrouter/openrouter/free")
            || lower.starts_with("groq/")
        {
            return CostTier::Free;
        }
    }
    if lower.contains("haiku")
        || lower.contains("luna")
        || lower.contains("flash")
        || lower.contains("5.6-sol")
    {
        return CostTier::UltraLow;
    }
    CostTier::Subscription
}

pub fn heuristic_baseline(
    kind: AgentKind,
    model_id: &str,
    label: &str,
    is_free_hint: bool,
    ctx: Option<u64>,
) -> ModelBenchmarkEntry {
    let lower = model_id.to_ascii_lowercase();
    let cost_tier = classify_cost_tier(kind, model_id, is_free_hint);

    let (coding, reasoning, speed, vision, default_ctx_k) =
        if lower.contains("opus-5-5")
            || lower == "opus"
            || (lower.contains("opus") && !lower.contains("opus-4-"))
        {
            (96.0, 96.0, 56.0, true, 1000)
        } else if lower.contains("gpt-6.2-astra") {
            (96.0, 97.0, 52.0, true, 272)
        } else if lower.contains("fable") {
            (93.0, 97.0, 48.0, true, 1000)
        } else if lower.contains("gemini-4-carbon") || lower == "gemini-pro-orchestrator" {
            (95.0, 96.0, 82.0, true, 1000)
        } else if lower.contains("orchestrator-neon") || lower.contains("gemini-4-neon") {
            (94.0, 93.0, 84.0, true, 1000)
        } else if lower.contains("orchestrator-argon")
            || lower.contains("orchestrator-g1-pro")
            || lower.contains("gemini-4-argon")
        {
            (93.0, 95.0, 68.0, true, 1000)
        } else if lower.contains("gpt-6.2-sol") {
            (94.0, 92.0, 87.0, true, 500)
        } else if lower.contains("gpt-6.1-sol") {
            (91.0, 89.0, 84.0, true, 500)
        } else if lower.contains("gpt-6-astra") {
            (91.0, 94.0, 54.0, true, 272)
        } else if lower.contains("sonnet") {
            (91.0, 90.0, 80.0, true, 1000)
        } else if lower.contains("gpt-6.1-terra") {
            (86.0, 84.0, 70.0, true, 500)
        } else if lower.contains("gemini-4-hydrogen") {
            (86.0, 85.0, 90.0, true, 1000)
        } else if lower.contains("gpt-6-luna") {
            (82.0, 80.0, 88.0, true, 1000)
        } else if lower.contains("haiku") {
            (80.0, 78.0, 96.0, true, 1000)
        } else if lower.contains("nemotron-3-ultra-550b") {
            (82.0, 85.0, 55.0, false, 262)
        } else if lower.contains("gpt-5-mini") {
            (80.0, 78.0, 88.0, true, 200)
        } else if lower.contains("gpt-4.1") {
            (79.0, 76.0, 84.0, true, 200)
        } else if lower.contains("deepseek-v4.1-flash") {
            (74.0, 75.0, 88.0, false, 200)
        } else if lower.contains("gemini-3.8-flash") {
            (72.0, 70.0, 96.0, true, 1000)
        } else if lower.contains("groq/qwen") || lower.contains("qwen3.8-27b") {
            (55.0, 55.0, 90.0, false, 32)
        } else if lower.contains("nemotron-3.5-super-vl") {
            (75.0, 76.0, 78.0, true, 1000)
        } else if lower.contains("codex-auto-review") {
            (91.0, 90.0, 82.0, true, 500)
        } else if lower.contains("gpt-reserve") {
            (88.0, 87.0, 80.0, true, 500)
        } else if lower.contains("big-pickle")
            || lower.contains("iceman")
            || lower.contains("beam")
            || lower.contains("tidepool")
            || lower.contains("longcat")
            || lower.contains("lightning-free")
        {
            (72.0, 72.0, 90.0, false, 200)
        } else if lower.contains("gpt-6-sol") || lower.contains("gpt-6.5") {
            (90.0, 89.0, 78.0, true, 500)
        } else if lower.contains("gemini-2.5-pro") || lower.contains("gemini-3.1-pro") {
            (84.0, 86.0, 72.0, true, 1000)
        } else if kind == AgentKind::Antigravity && lower.contains("orchestrator") {
            (93.0, 94.0, 72.0, true, 1000)
        } else if lower.contains("pro") || lower.contains("max") || lower.contains("ultra") {
            (84.0, 85.0, 68.0, true, 256)
        } else {
            (
                74.0,
                72.0,
                80.0,
                lower.contains("vl") || lower.contains("flash"),
                128,
            )
        };

    ModelBenchmarkEntry {
        key: model_key(kind, model_id),
        kind,
        model_id: model_id.to_string(),
        label: label.to_string(),
        cost_tier,
        coding_score: coding,
        reasoning_score: reasoning,
        speed_score: speed,
        vision_capable: vision,
        context_k: ctx.map(|c| (c / 1000) as u32).unwrap_or(default_ctx_k),
        avg_latency_ms: 0,
        avg_tokens: 0,
        measured_runs: 0,
        pass_runs: 0,
        last_error: None,
        last_tested_iso: None,
        is_empirical: false,
        by_task: BTreeMap::new(),
    }
}

pub fn load_benchmarks() -> BenchmarkStore {
    load_benchmarks_from(&benchmarks_path())
}

pub fn load_benchmarks_from(path: &Path) -> BenchmarkStore {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return BenchmarkStore::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_benchmarks(store: &BenchmarkStore) -> Result<(), String> {
    save_benchmarks_to(&benchmarks_path(), store)
}

pub fn save_benchmarks_to(path: &Path, store: &BenchmarkStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    let json = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub(super) fn task_class_storage_key(tc: TaskClass) -> &'static str {
    match tc {
        TaskClass::Simple => "simple",
        TaskClass::CodingMedium => "coding",
        TaskClass::DeepArchitecture => "deep",
        TaskClass::VisionOrMegaContext => "vision",
    }
}

pub fn record_turn_observation(
    store: &mut BenchmarkStore,
    kind: AgentKind,
    model_id: &str,
    label: &str,
    latency_ms: u64,
    total_tokens: u64,
    succeeded: bool,
    err: Option<String>,
) {
    record_turn_observation_for_task(
        store,
        kind,
        model_id,
        label,
        latency_ms,
        total_tokens,
        succeeded,
        err,
        None,
    );
}

pub fn record_turn_observation_for_task(
    store: &mut BenchmarkStore,
    kind: AgentKind,
    model_id: &str,
    label: &str,
    latency_ms: u64,
    total_tokens: u64,
    succeeded: bool,
    err: Option<String>,
    task_class: Option<TaskClass>,
) {
    if model_id.trim().is_empty() {
        return;
    }
    let key = model_key(kind, model_id);
    let entry = store
        .entries
        .entry(key)
        .or_insert_with(|| heuristic_baseline(kind, model_id, label, false, None));

    let prev = entry.measured_runs as u64;
    entry.measured_runs = entry.measured_runs.saturating_add(1);
    if succeeded {
        entry.pass_runs = entry.pass_runs.saturating_add(1);
    }
    if let Some(tc) = task_class {
        let bucket = entry
            .by_task
            .entry(task_class_storage_key(tc).to_string())
            .or_default();
        let outcome = if succeeded { 1.0f32 } else { 0.0f32 };
        bucket.ema_pass_rate = if bucket.measured_runs == 0 {
            outcome
        } else {
            bucket.ema_pass_rate * 0.75 + outcome * 0.25
        };
        bucket.measured_runs = bucket.measured_runs.saturating_add(1);
        if succeeded {
            bucket.pass_runs = bucket.pass_runs.saturating_add(1);
        }
    }
    entry.last_error = if succeeded { None } else { err };
    if latency_ms > 0 {
        entry.avg_latency_ms = if prev == 0 || entry.avg_latency_ms == 0 {
            latency_ms
        } else {
            (entry.avg_latency_ms * prev.min(6) + latency_ms) / (prev.min(6) + 1)
        };
        entry.speed_score = match entry.avg_latency_ms {
            0..=3000 => 95.0,
            3001..=7000 => 88.0,
            7001..=14000 => 76.0,
            14001..=25000 => 60.0,
            _ => 38.0,
        };
    }
    if total_tokens > 0 {
        entry.avg_tokens = if prev == 0 || entry.avg_tokens == 0 {
            total_tokens
        } else {
            (entry.avg_tokens * prev.min(6) + total_tokens) / (prev.min(6) + 1)
        };
    }
    entry.last_tested_iso = Some(Utc::now().format("%Y-%m-%d %H:%M").to_string());
    entry.is_empirical = true;
    store.updated_at_utc = Utc::now().timestamp();
}
