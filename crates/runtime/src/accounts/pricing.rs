//! Clasificación de tareas, tarifas API equivalentes y persistencia de eventos/estadísticas de uso.

use std::path::{Path, PathBuf};

use crate::skills::app_data_dir;

use super::types::{PersistedModelUsage, UsageEvent};

/// Clasifica un turno en una categoría accionable de telemetría
/// (`3d_blender`, `roblox`, `math_music`, `video`, `pc_control`, `debug`, `review`, `coding`, `chat`).
pub fn classify_task_category(prompt: &str, project: Option<&str>, tools: &[String]) -> &'static str {
    let low = prompt.to_ascii_lowercase();
    let proj_low = project.unwrap_or("").to_ascii_lowercase();
    let has_tool = |pat: &str| tools.iter().any(|t| t.to_ascii_lowercase().contains(pat));

    if has_tool("blender")
        || low.contains("blender")
        || low.contains("hunyuan")
        || low.contains("trellis")
        || low.contains(".glb")
        || low.contains("modelado 3d")
        || low.contains("3d")
    {
        return "3d_blender";
    }
    if has_tool("roblox")
        || low.contains("roblox")
        || low.contains("luau")
        || low.contains("rojo")
        || low.contains("remoteevent")
        || low.contains("rbxlx")
        || proj_low.contains("roblox")
    {
        return "roblox";
    }
    if has_tool("evolve")
        || has_tool("lean")
        || has_tool("reaper")
        || low.contains("lean 4")
        || low.contains("midi")
        || low.contains("teorema")
        || low.contains("música")
        || low.contains("musica")
    {
        return "math_music";
    }
    if has_tool("video")
        || low.contains("video")
        || low.contains("keyframe")
        || low.contains("ffmpeg")
    {
        return "video";
    }
    if has_tool("pc_") || has_tool("chrome") || low.contains("chrome") || low.contains("pantalla") {
        return "pc_control";
    }
    if has_tool("debug_probes")
        || has_tool("retrace")
        || low.contains("bug")
        || low.contains("error")
        || low.contains("fix")
        || low.contains("arregla")
        || low.contains("falla")
    {
        return "debug";
    }
    if has_tool("diff_radar")
        || low.contains("review")
        || low.contains("revisa")
        || low.contains("audita")
    {
        return "review";
    }
    if has_tool("edit_file")
        || has_tool("write_file")
        || has_tool("fs_patch")
        || has_tool("run_command")
        || low.contains("implementa")
        || low.contains("compila")
        || low.contains("cargo")
        || low.contains("rust")
    {
        return "coding";
    }
    "chat"
}

/// Tarifas API de referencia `(entrada_por_1M, salida_por_1M, cache_por_1M)` en USD.
pub fn api_rates_per_1m(model_hint: &str) -> (f64, f64, f64) {
    let lower = model_hint.to_ascii_lowercase();
    if lower.contains("opus-5-5") || lower.contains("opus 5.5") || lower.ends_with("opus") {
        (4.0, 20.0, 0.40)
    } else if lower.contains("fable") {
        (6.0, 30.0, 0.60)
    } else if lower.contains("sonnet") {
        (2.0, 10.0, 0.20)
    } else if lower.contains("haiku") {
        (0.25, 1.25, 0.025)
    } else if lower.contains("astra") {
        (9.0, 45.0, 0.90)
    } else if lower.contains("terra") {
        (3.0, 15.0, 0.30)
    } else if lower.contains("sol") {
        (2.0, 10.0, 0.20)
    } else if lower.contains("luna") {
        (0.25, 1.25, 0.025)
    } else if lower.contains("carbon") {
        (4.0, 20.0, 0.20)
    } else if lower.contains("neon") {
        (3.0, 15.0, 0.15)
    } else if lower.contains("argon") || lower.contains("g1-pro") {
        (4.0, 20.0, 0.20)
    } else if lower.contains("hydrogen") {
        (1.0, 5.0, 0.05)
    } else if lower.contains("3.8-flash") || lower.contains("3.8 flash") {
        (0.15, 0.60, 0.015)
    } else if lower.contains("deepseek")
        || lower.contains("big-pickle")
        || lower.contains("nemotron")
        || lower.contains("free")
    {
        (0.20, 0.80, 0.02)
    } else {
        (2.0, 10.0, 0.20)
    }
}

/// Indica si la etiqueta de modelo corresponde a un nivel gratuito ($0).
pub fn is_free_model_label(model_hint: &str) -> bool {
    let lower = model_hint.to_ascii_lowercase();
    lower.contains("free")
        || lower.contains("gratis")
        || lower.contains("opencode")
        || lower.contains("big-pickle")
        || lower.contains("copilot")
}

/// Estima el costo equivalente en API comercial USD para los tokens reportados.
pub fn estimate_api_cost_usd(model_hint: &str, input: u64, output: u64, cache: u64) -> f64 {
    let (in_rate, out_rate, cache_rate) = api_rates_per_1m(model_hint);
    let lower = model_hint.to_ascii_lowercase();
    // OpenAI/Codex incluye los tokens cacheados dentro de `input_tokens`;
    // Antigravity/Gemini, Claude y OpenCode los reportan por separado.
    let input_includes_cache = lower.starts_with("codex") || lower.contains("gpt-");
    let non_cached_in = if input_includes_cache {
        input.saturating_sub(cache.min(input)) as f64
    } else {
        input as f64
    };
    (non_cached_in * in_rate + (output as f64) * out_rate + (cache as f64) * cache_rate)
        / 1_000_000.0
}

/// Calcula los USD exactos ahorrados por aciertos de KV-Cache frente a tarifa de entrada normal.
pub fn estimate_cache_saved_usd(model_hint: &str, cache: u64) -> f64 {
    let (in_rate, _out_rate, cache_rate) = api_rates_per_1m(model_hint);
    let delta = (in_rate - cache_rate).max(0.0);
    (cache as f64) * delta / 1_000_000.0
}

fn usage_events_path() -> PathBuf {
    app_data_dir().join("usage_events.jsonl")
}

/// Añade un evento de uso al archivo principal `usage_events.jsonl`.
pub fn append_usage_event(ev: &UsageEvent) {
    append_usage_event_to(&usage_events_path(), ev);
}

/// Añade un evento de uso en formato JSONL a la ruta especificada.
pub fn append_usage_event_to(path: &Path, ev: &UsageEvent) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(line) = serde_json::to_string(ev)
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
}

/// Carga todos los eventos de uso desde `app_data_dir()/usage_events.jsonl`.
pub fn load_usage_events() -> Vec<UsageEvent> {
    load_usage_events_from(&usage_events_path())
}

/// Carga eventos de uso desde un archivo JSONL dado.
pub fn load_usage_events_from(path: &Path) -> Vec<UsageEvent> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| serde_json::from_str::<UsageEvent>(line).ok())
        .collect()
}

fn usage_stats_path() -> PathBuf {
    app_data_dir().join("usage_stats.json")
}

/// Carga el acumulado histórico `usage_stats.json`.
pub fn load_usage_stats() -> std::collections::HashMap<String, PersistedModelUsage> {
    let Ok(raw) = std::fs::read_to_string(usage_stats_path()) else {
        return std::collections::HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Persiste el mapa acumulado `usage_stats.json`.
pub fn save_usage_stats(stats: &std::collections::HashMap<String, PersistedModelUsage>) {
    let path = usage_stats_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(stats) {
        let _ = std::fs::write(path, json);
    }
}
