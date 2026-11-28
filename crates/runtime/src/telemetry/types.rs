//! Tipos de eventos de telemetría, casos de evaluación, micro-skills y trazas conductuales.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Evento estructurado persistido en `telemetry.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TelemetryEvent {
    ToolRun {
        ts_utc: i64,
        tool: String,
        model_key: String,
        ok: bool,
        #[serde(default)]
        latency_ms: u64,
    },
    DiffFeedback {
        ts_utc: i64,
        model_key: String,
        accepted: bool,
        hunks: u32,
    },
    BurnAnomaly {
        ts_utc: i64,
        model_key: String,
        tokens: u64,
        tool_calls: u32,
        modified_files: u32,
        reason: String,
    },
    QuotaFailover {
        ts_utc: i64,
        from_engine: String,
        to_model: String,
        reason: String,
    },
    TokenSaving {
        ts_utc: i64,
        source: String,
        raw_bytes: u64,
        kept_bytes: u64,
        est_tokens_saved: u64,
        #[serde(default)]
        detail: String,
    },
    /// Latencia real al primer token (TTFT), velocidad (`tok/s`) y acierto de KV-cache.
    TurnTiming {
        ts_utc: i64,
        engine: String,
        model_key: String,
        ttft_ms: u64,
        total_ms: u64,
        tokens_per_sec: f32,
        cache_hit_ratio_pct: f32,
    },
    /// Registro local (sin PII ni código) de caídas o recuperaciones del proceso.
    SessionCrash {
        ts_utc: i64,
        os: String,
        component: String,
        exit_code: i32,
        recoverable: bool,
    },
    /// Métricas de transporte móvil (Wi-Fi LAN vs Relay 4G vs IA local) y cifrado E2EE.
    MobileTransport {
        ts_utc: i64,
        route: String,
        rtt_ms: u64,
        failover_triggered: bool,
        e2ee_ok: bool,
    },
    /// Éxito, duración y puntuación de flujos en verticales (Blender, Roblox, Audio, Mate, Música, Video).
    VerticalWorkflow {
        ts_utc: i64,
        domain: String,
        action: String,
        ok: bool,
        duration_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        score: Option<f32>,
    },
    /// Ciclo de vida de trabajos largos (`/goal`) y rotaciones preventivas (sin PII).
    LongRun {
        ts_utc: i64,
        action: String,
        iteration: u32,
        max_iterations: u32,
        ok: bool,
        #[serde(default)]
        detail: String,
    },
    /// Fallos silenciosos internos (respuesta vacía sin error, active_run desincronizado, NDJSON malformado).
    SilentFailure {
        ts_utc: i64,
        component: String,
        engine: String,
        #[serde(default)]
        detail: String,
    },
    /// Muestreo liviano de fluidez UI (`>16 ms` por frame / redraws por ventana de 10 s).
    UiJank {
        ts_utc: i64,
        slow_frames: u32,
        max_frame_ms: u64,
        redraws_10s: u32,
    },
}

impl TelemetryEvent {
    /// Timestamp Unix UTC (segundos) del evento.
    pub fn ts_utc(&self) -> i64 {
        match self {
            Self::ToolRun { ts_utc, .. }
            | Self::DiffFeedback { ts_utc, .. }
            | Self::BurnAnomaly { ts_utc, .. }
            | Self::QuotaFailover { ts_utc, .. }
            | Self::TokenSaving { ts_utc, .. }
            | Self::TurnTiming { ts_utc, .. }
            | Self::SessionCrash { ts_utc, .. }
            | Self::MobileTransport { ts_utc, .. }
            | Self::VerticalWorkflow { ts_utc, .. }
            | Self::LongRun { ts_utc, .. }
            | Self::SilentFailure { ts_utc, .. }
            | Self::UiJank { ts_utc, .. } => *ts_utc,
        }
    }
}

/// Caso de regresión capturado en `evals.jsonl` tras `/undo` o fallos de turno.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalCase {
    pub ts_utc: i64,
    pub project: String,
    pub model_key: String,
    pub category: String,
    pub prompt_preview: String,
    pub error_summary: String,
}

/// Métricas agregadas de salud y latencia por herramienta MCP/CLI.
#[derive(Debug, Clone, Default)]
pub struct ToolHealthRow {
    pub tool: String,
    pub calls: u32,
    pub failures: u32,
    pub fail_rate_pct: f32,
    pub avg_latency_ms: u64,
}

/// Salud agregada por vertical especializado (Blender, Roblox, Audio, Mate, Música, Video).
#[derive(Debug, Clone, Default)]
pub struct VerticalHealthRow {
    pub domain: String,
    pub runs: u32,
    pub ok_runs: u32,
    pub pass_rate_pct: f32,
    pub avg_duration_ms: u64,
}

/// Resumen agregado de telemetría mostrado en el panel de uso e insights.
#[derive(Debug, Clone, Default)]
pub struct TelemetrySummary {
    pub diff_accepted: u32,
    pub diff_rejected: u32,
    pub diff_acceptance_pct: Option<f32>,
    pub total_tool_calls: u32,
    pub failed_tool_calls: u32,
    pub tool_failure_pct: f32,
    pub top_problem_tools: Vec<ToolHealthRow>,
    pub burn_anomalies: u32,
    pub quota_failovers: u32,
    pub total_bytes_saved: u64,
    pub total_tokens_saved: u64,
    pub savings_by_source: Vec<(String, u64, u32)>,
    pub eval_cases_count: usize,
    pub avg_ttft_ms: Option<u64>,
    pub p95_ttft_ms: Option<u64>,
    pub avg_tokens_per_sec: Option<f32>,
    pub avg_cache_hit_pct: Option<f32>,
    pub session_crashes: u32,
    pub mobile_lan_pct: Option<f32>,
    pub mobile_failovers: u32,
    pub vertical_health: Vec<VerticalHealthRow>,
    pub long_run_events: u32,
    pub long_run_watchdogs: u32,
    pub long_run_verify_fails: u32,
    pub silent_failures: u32,
    pub ui_jank_frames: u32,
    pub max_ui_frame_ms: u64,
    pub product_insights: Vec<String>,
}

/// Almacén por proyecto de comandos verificados de build/test (`.cockpit/micro_skills.json`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MicroSkillsStore {
    pub commands: Vec<MicroSkillEntry>,
}

/// Entrada individual de micro-skill verificado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicroSkillEntry {
    pub kind: String,
    pub command: String,
    pub hits: u32,
    pub last_ok_utc: i64,
}

impl MicroSkillsStore {
    pub(super) fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(super) fn sort_by_usage(&mut self) {
        self.commands
            .sort_by_key(|entry| Reverse((entry.hits, entry.last_ok_utc)));
    }
}

/// Traza saneada de caja negra por turno (`traces/trace_log.jsonl`), sin código ni prompts crudos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrajectoryTrace {
    pub ts_utc: i64,
    pub engine: String,
    pub model: String,
    pub task_class: String,
    pub read_only: bool,
    #[serde(default)]
    pub tool_sequence: Vec<String>,
    #[serde(default)]
    pub tool_failures: u32,
    #[serde(default)]
    pub thinking_chars: usize,
    #[serde(default)]
    pub thinking_aborted: bool,
    #[serde(default)]
    pub loop_aborted: bool,
    #[serde(default)]
    pub modified_files_count: usize,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_signature: Option<String>,
}

/// Estadísticas conductuales por pareja `(modelo, clase_de_tarea)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BehavioralGroupStats {
    pub model: String,
    pub task_class: String,
    pub runs: usize,
    pub passes: usize,
    pub pass_rate_pct: f32,
    pub avg_tokens: u64,
    pub avg_latency_ms: u64,
    pub avg_thinking_chars: usize,
    pub top_failure_signature: Option<String>,
}

/// Informe global del analizador de huellas conductuales sobre `trace_log.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BehavioralReport {
    pub total_traces: usize,
    pub overall_pass_rate_pct: f32,
    pub early_aborts_count: usize,
    pub open_cot_traces: usize,
    pub black_box_traces: usize,
    pub failure_signature_counts: HashMap<String, usize>,
    pub model_task_matrix: Vec<BehavioralGroupStats>,
    pub behavioral_hints: Vec<String>,
}
