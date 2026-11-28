//! Tipos de reporte y utilidades métricas del benchmark determinista del paper.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// Fila de ablación comparando baseline vs salida optimizada.
#[derive(Serialize)]
pub(crate) struct AblationRow {
    pub category: String,
    pub case_name: String,
    pub baseline_bytes: usize,
    pub optimized_bytes: usize,
    pub baseline_est_tokens: usize,
    pub optimized_est_tokens: usize,
    pub reduction_pct: f64,
    pub latency_us: u128,
    pub notes: String,
}

/// Fila de escenario de validación para `LoopGuard`.
#[derive(Serialize)]
pub(crate) struct GuardScenarioRow {
    pub scenario: String,
    pub expected_trigger: bool,
    pub triggered: bool,
    pub verdict_kind: String,
    pub trigger_step: Option<usize>,
    pub total_steps: usize,
}

/// Fila de validación del clasificador determinista de prompts del router.
#[derive(Serialize)]
pub(crate) struct RoutingRow {
    pub prompt: String,
    pub has_images: bool,
    pub expected_class: String,
    pub predicted_class: String,
    pub correct: bool,
    pub latency_us: u128,
}

/// Resumen agregado del reporte determinista.
#[derive(Serialize)]
pub(crate) struct SummaryStats {
    pub skeleton_avg_reduction_pct: f64,
    pub cli_filter_avg_reduction_pct: f64,
    pub compaction_capsule_reduction_pct: f64,
    pub compaction_handoff_reduction_pct: f64,
    pub observation_masking_reduction_pct: f64,
    pub loop_guard_true_positives: usize,
    pub loop_guard_false_positives: usize,
    pub routing_accuracy_pct: f64,
}

/// Reporte completo serializado en JSON.
#[derive(Serialize)]
pub(crate) struct BenchmarkReport {
    pub generated_at_utc: String,
    pub repo_root: String,
    pub token_estimator: String,
    pub ablation_rows: Vec<AblationRow>,
    pub loop_guard_rows: Vec<GuardScenarioRow>,
    pub routing_rows: Vec<RoutingRow>,
    pub summary: SummaryStats,
}

/// Estima tokens con la aproximación determinista estándar de 4 caracteres por token.
pub(crate) fn est_tokens(s: &str) -> usize {
    s.chars().count().div_ceil(4)
}

/// Calcula el porcentaje de reducción entre baseline y resultado optimizado.
pub(crate) fn reduction_pct(base: usize, opt: usize) -> f64 {
    if base == 0 {
        0.0
    } else {
        ((base as f64 - opt as f64) / base as f64) * 100.0
    }
}

/// Redondea un porcentaje a dos decimales.
pub(crate) fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

/// Calcula la media aritmética de una serie de porcentajes.
pub(crate) fn avg(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

/// Resuelve la raíz del repositorio a partir de `CARGO_MANIFEST_DIR`.
pub(crate) fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(&manifest_dir)
        .to_path_buf()
}
