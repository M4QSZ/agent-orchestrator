//! Persistencia JSONL con bloqueo de archivo OS y almacenamiento de micro-skills por proyecto.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::types::{EvalCase, MicroSkillEntry, MicroSkillsStore, TelemetryEvent, TrajectoryTrace};
use crate::skills::app_data_dir;

fn telemetry_path() -> PathBuf {
    app_data_dir().join("telemetry.jsonl")
}

fn evals_path() -> PathBuf {
    app_data_dir().join("evals.jsonl")
}

/// Ruta al registro saneado de trayectorias `traces/trace_log.jsonl`.
pub fn trace_log_path() -> PathBuf {
    app_data_dir().join("traces").join("trace_log.jsonl")
}

/// Añade un evento de telemetría a `telemetry.jsonl` (compactando automáticamente si supera 1.5 MB).
pub fn append_event(ev: &TelemetryEvent) {
    crate::incident_inbox::telemetry(ev);
    append_jsonl_capped(&telemetry_path(), ev, 1_500_000, 2_500);
}

/// Registra ahorros reales medidos por optimizaciones (`cli_filter`, `read_dedup`, `fs_compact`, `cloud_3d`).
pub fn record_token_saving(source: &str, raw_bytes: usize, kept_bytes: usize, detail: &str) {
    if cfg!(test) || raw_bytes <= kept_bytes {
        return;
    }
    let saved = raw_bytes - kept_bytes;
    if saved < 128 {
        return;
    }
    let est_tokens = ((saved / 4).max(1)) as u64;
    let ev = TelemetryEvent::TokenSaving {
        ts_utc: chrono::Utc::now().timestamp(),
        source: source.to_string(),
        raw_bytes: raw_bytes as u64,
        kept_bytes: kept_bytes as u64,
        est_tokens_saved: est_tokens,
        detail: detail.chars().take(120).collect(),
    };
    append_event(&ev);
}

/// Registra latencia TTFT, rendimiento (`tok/s`) y tasa de acierto de KV-cache por turno.
pub fn record_turn_timing(
    engine: &str,
    model_key: &str,
    ttft_ms: u64,
    total_ms: u64,
    tokens_per_sec: f32,
    cache_hit_ratio_pct: f32,
) {
    if cfg!(test) {
        return;
    }
    append_event(&TelemetryEvent::TurnTiming {
        ts_utc: chrono::Utc::now().timestamp(),
        engine: engine.to_string(),
        model_key: model_key.to_string(),
        ttft_ms,
        total_ms,
        tokens_per_sec: tokens_per_sec.max(0.0),
        cache_hit_ratio_pct: cache_hit_ratio_pct.clamp(0.0, 100.0),
    });
}

/// Registra una caída o cierre anómalo local (sin PII ni contenido de usuario).
pub fn record_session_crash(component: &str, exit_code: i32, recoverable: bool) {
    if cfg!(test) {
        return;
    }
    append_event(&TelemetryEvent::SessionCrash {
        ts_utc: chrono::Utc::now().timestamp(),
        os: std::env::consts::OS.to_string(),
        component: component.to_string(),
        exit_code,
        recoverable,
    });
}

/// Registra métricas de red móvil (LAN vs Relay 4G vs IA local) y estado E2EE.
pub fn record_mobile_transport(route: &str, rtt_ms: u64, failover_triggered: bool, e2ee_ok: bool) {
    if cfg!(test) {
        return;
    }
    append_event(&TelemetryEvent::MobileTransport {
        ts_utc: chrono::Utc::now().timestamp(),
        route: route.to_string(),
        rtt_ms,
        failover_triggered,
        e2ee_ok,
    });
}

/// Registra una ejecución en cualquiera de los 6 verticales (`blender`, `roblox`, `audio`, `math`, `music`, `video`).
pub fn record_vertical_workflow(
    domain: &str,
    action: &str,
    ok: bool,
    duration_ms: u64,
    score: Option<f32>,
) {
    if cfg!(test) {
        return;
    }
    append_event(&TelemetryEvent::VerticalWorkflow {
        ts_utc: chrono::Utc::now().timestamp(),
        domain: domain.to_string(),
        action: action.to_string(),
        ok,
        duration_ms,
        score,
    });
}

/// Registra un hito del motor de trabajos largos (`/goal`) sin PII.
pub fn record_long_run(
    action: &str,
    iteration: u32,
    max_iterations: u32,
    ok: bool,
    detail: &str,
) {
    if cfg!(test) {
        return;
    }
    append_event(&TelemetryEvent::LongRun {
        ts_utc: chrono::Utc::now().timestamp(),
        action: action.to_string(),
        iteration,
        max_iterations,
        ok,
        detail: detail.chars().take(120).collect(),
    });
}

/// Registra un fallo silencioso interno (respuesta vacía, desincronización, parseo NDJSON).
pub fn record_silent_failure(component: &str, engine: &str, detail: &str) {
    if cfg!(test) {
        return;
    }
    append_event(&TelemetryEvent::SilentFailure {
        ts_utc: chrono::Utc::now().timestamp(),
        component: component.to_string(),
        engine: engine.to_string(),
        detail: detail.chars().take(120).collect(),
    });
}

/// Registra una muestra agregada de jank UI (frames `>16 ms` y redraws en 10 s).
pub fn record_ui_jank(slow_frames: u32, max_frame_ms: u64, redraws_10s: u32) {
    if cfg!(test) {
        return;
    }
    append_event(&TelemetryEvent::UiJank {
        ts_utc: chrono::Utc::now().timestamp(),
        slow_frames,
        max_frame_ms,
        redraws_10s,
    });
}

/// Añade un caso de regresión a `evals.jsonl` (compactando si supera 512 KB).
pub fn append_eval_case(case: &EvalCase) {
    append_jsonl_capped(&evals_path(), case, 512_000, 300);
}

/// Carga todos los eventos de `telemetry.jsonl`.
pub fn load_events() -> Vec<TelemetryEvent> {
    load_jsonl(&telemetry_path())
}

/// Carga todos los casos de regresión de `evals.jsonl`.
pub fn load_eval_cases() -> Vec<EvalCase> {
    load_jsonl(&evals_path())
}

/// Añade una traza saneada de turno a `traces/trace_log.jsonl` (compactando si supera 1 MB).
pub fn append_trajectory_trace(trace: &TrajectoryTrace) {
    append_jsonl_capped(&trace_log_path(), trace, 1_000_000, 400);
}

/// Carga todas las trazas saneadas de `traces/trace_log.jsonl`.
pub fn load_trajectory_traces() -> Vec<TrajectoryTrace> {
    load_jsonl(&trace_log_path())
}

/// Registra un comando verificado de build/test en `.cockpit/micro_skills.json`.
pub fn record_micro_skill(project_root: &Path, kind: &str, command: &str) {
    if kind.trim().is_empty() || command.trim().is_empty() {
        return;
    }
    let dir = project_root.join(".cockpit");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(lock) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("micro_skills.lock"))
    else {
        return;
    };
    if lock.lock().is_err() {
        return;
    }

    let path = dir.join("micro_skills.json");
    let mut store = MicroSkillsStore::load(&path);
    let now = chrono::Utc::now().timestamp();
    if let Some(entry) = store
        .commands
        .iter_mut()
        .find(|entry| entry.kind == kind && entry.command == command)
    {
        entry.hits = entry.hits.saturating_add(1);
        entry.last_ok_utc = now;
    } else {
        store.commands.push(MicroSkillEntry {
            kind: kind.to_owned(),
            command: command.to_owned(),
            hits: 1,
            last_ok_utc: now,
        });
    }
    store.sort_by_usage();
    store.commands.truncate(8);
    if let Ok(bytes) = serde_json::to_vec_pretty(&store) {
        let _ = crate::workspace_state::atomic_write_bytes(&path, &bytes);
    }
}

/// Devuelve los 3 comandos verificados más usados en un resumen compacto de dos líneas.
pub fn load_micro_skills_brief(project_root: &Path) -> Option<String> {
    let mut store = MicroSkillsStore::load(&project_root.join(".cockpit/micro_skills.json"));
    if store.commands.is_empty() {
        return None;
    }

    store.sort_by_usage();
    let summary = store
        .commands
        .iter()
        .take(3)
        .map(|entry| {
            let kind = entry.kind.replace(['\r', '\n'], " ");
            let command = entry
                .command
                .replace("\r\n", "\\n")
                .replace('\n', "\\n")
                .replace('\r', "\\r");
            format!("{kind}: {command}")
        })
        .collect::<Vec<_>>()
        .join(" | ");
    Some(format!("[Micro-skills verificados]\n{summary}"))
}

#[cfg(test)]
pub(super) fn append_jsonl<T: Serialize>(path: &Path, item: &T) {
    append_jsonl_capped(path, item, 0, 0);
}

fn write_jsonl_capped_sync(path: &Path, line: &str, max_bytes: u64, keep_lines: usize) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = f.lock();
        let _ = f.write_all(line.as_bytes());
        let _ = f.flush();
    }
    if max_bytes > 0
        && keep_lines > 0
        && let Ok(meta) = std::fs::metadata(path)
        && meta.len() > max_bytes
    {
        compact_jsonl_tail(path, keep_lines);
    }
}

fn telemetry_io_tx() -> &'static std::sync::mpsc::SyncSender<(std::path::PathBuf, String, u64, usize)> {
    static TX: std::sync::OnceLock<std::sync::mpsc::SyncSender<(std::path::PathBuf, String, u64, usize)>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<(std::path::PathBuf, String, u64, usize)>(256);
        let _ = std::thread::Builder::new()
            .name("cockpit-telemetry-io".into())
            .spawn(move || {
                while let Ok((path, line, max_bytes, keep_lines)) = rx.recv() {
                    write_jsonl_capped_sync(&path, &line, max_bytes, keep_lines);
                }
            });
        tx
    })
}

/// Añade una línea JSONL y, si `max_bytes > 0` y el archivo supera el umbral,
/// conserva atómicamente solo las últimas `keep_lines` líneas para evitar crecimiento infinito.
pub(super) fn append_jsonl_capped<T: Serialize>(
    path: &Path,
    item: &T,
    max_bytes: u64,
    keep_lines: usize,
) {
    let Ok(mut buf) = serde_json::to_string(item) else {
        return;
    };
    buf.push('\n');
    if cfg!(test) {
        write_jsonl_capped_sync(path, &buf, max_bytes, keep_lines);
        return;
    }
    if telemetry_io_tx()
        .try_send((path.to_path_buf(), buf, max_bytes, keep_lines))
        .is_err()
    {
        // Drop telemetry on full channel rather than blocking hot MCP/UI paths.
    }
}

/// Reemplaza un archivo JSONL conservando únicamente sus últimas `keep_lines` líneas válidas.
pub(super) fn compact_jsonl_tail(path: &Path, keep_lines: usize) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let lines: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() <= keep_lines {
        return;
    }
    let start = lines.len().saturating_sub(keep_lines);
    let mut trimmed = String::with_capacity(lines[start..].iter().map(|l| l.len() + 1).sum());
    for line in &lines[start..] {
        trimmed.push_str(line);
        trimmed.push('\n');
    }
    let _ = crate::workspace_state::atomic_write_bytes(path, trimmed.as_bytes());
}

pub(super) fn load_jsonl<T: for<'de> Deserialize<'de>>(path: &Path) -> Vec<T> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(item) = serde_json::from_str::<T>(trimmed) {
            out.push(item);
        } else if trimmed.contains("}{") {
            let stream = serde_json::Deserializer::from_str(trimmed).into_iter::<T>();
            for item in stream.flatten() {
                out.push(item);
            }
        }
    }
    out
}

#[cfg(test)]
mod cap_tests {
    use super::*;

    #[test]
    fn compact_jsonl_tail_caps_disk_growth_keeping_newest_lines() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("telemetry_cap.jsonl");
        for i in 0..50u32 {
            append_jsonl_capped(&file, &serde_json::json!({ "idx": i, "pad": "0123456789abcdef" }), 400, 10);
        }
        let raw = std::fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = raw.lines().collect();
        assert!(lines.len() <= 20, "expected capped file, got {} lines", lines.len());
        let last: serde_json::Value = serde_json::from_str(lines.last().unwrap()).unwrap();
        assert_eq!(last["idx"], 49);
    }
}
