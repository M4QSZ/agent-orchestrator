//! Tipos de datos compartidos del enrutador, benchmarks, presupuesto y políticas de esfuerzo.

use std::collections::BTreeMap;

use orchestrator_core::AgentKind;
use serde::{Deserialize, Serialize};

use crate::accounts::PlanQuotaWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelRole {
    /// Modelos rápidos/ligeros restringidos a búsqueda online, resúmenes y consultas sin código.
    InfoOnly,
    /// Modelos capaces de leer, auditar, revisar, pulir y escribir código.
    CodeCapable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DelegateIntent {
    /// Consulta sin código, resumen rápido o búsqueda de información online.
    InfoSearch,
    /// 3D / CAD / Blender / Roblox Studio / geometría espacial y shaders.
    Spatial3D,
    /// Inspección visual, layout UI, capturas y grounding multimodal.
    VisionUi,
    /// Auditoría de código, revisión, pulido, búsqueda de bugs o mejoras puntuales.
    CodeReviewPolish,
    /// Creación de nuevas funcionalidades, módulos, archivos o implementación desde cero.
    CodeCreate,
}

impl DelegateIntent {
    pub fn label_es(self) -> &'static str {
        match self {
            Self::InfoSearch => "Búsqueda/Info",
            Self::Spatial3D => "3D/Espacial/CAD",
            Self::VisionUi => "Visión/UI",
            Self::CodeReviewPolish => "Revisión/Pulido",
            Self::CodeCreate => "Creación",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskClass {
    Simple,
    CodingMedium,
    DeepArchitecture,
    VisionOrMegaContext,
}

impl TaskClass {
    pub fn label_es(self) -> &'static str {
        match self {
            Self::Simple => "Simple · Ahorro ($0/Rápido)",
            Self::CodingMedium => "Código · Equilibrado",
            Self::DeepArchitecture => "Complejo · Máxima capacidad",
            Self::VisionOrMegaContext => "Visión / Contexto 1M",
        }
    }

    pub fn effort_hint(self) -> &'static str {
        match self {
            Self::Simple => "low",
            Self::CodingMedium => "medium",
            Self::DeepArchitecture | Self::VisionOrMegaContext => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CostTier {
    Free,
    UltraLow,
    Subscription,
    GoInactive,
    UnverifiedApi,
}

impl CostTier {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Free => "GRATIS",
            Self::UltraLow => "ECONÓMICO",
            Self::Subscription => "PLAN",
            Self::GoInactive => "GO INACTIVO",
            Self::UnverifiedApi => "API SIN TARIFA VERIFICADA",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelBenchmarkEntry {
    pub key: String,
    pub kind: AgentKind,
    pub model_id: String,
    pub label: String,
    pub cost_tier: CostTier,
    pub coding_score: f32,
    pub reasoning_score: f32,
    pub speed_score: f32,
    pub vision_capable: bool,
    pub context_k: u32,
    #[serde(default)]
    pub avg_latency_ms: u64,
    #[serde(default)]
    pub avg_tokens: u64,
    #[serde(default)]
    pub measured_runs: u32,
    #[serde(default)]
    pub pass_runs: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub last_tested_iso: Option<String>,
    #[serde(default)]
    pub is_empirical: bool,
    #[serde(default)]
    pub by_task: BTreeMap<String, TaskRunStats>,
}

impl ModelBenchmarkEntry {
    pub fn pass_rate_pct(&self) -> f32 {
        if self.measured_runs == 0 {
            self.coding_score
        } else {
            (self.pass_runs as f32 / self.measured_runs as f32) * 100.0
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaskRunStats {
    #[serde(default)]
    pub measured_runs: u32,
    #[serde(default)]
    pub pass_runs: u32,
    /// Tasa de éxito con decaimiento exponencial (`0.0..=1.0`, `alpha=0.25`) por `TaskClass`.
    #[serde(default)]
    pub ema_pass_rate: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct StickyCacheHint {
    pub kind: AgentKind,
    pub cached_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BenchmarkStore {
    #[serde(default)]
    pub updated_at_utc: i64,
    #[serde(default)]
    pub entries: BTreeMap<String, ModelBenchmarkEntry>,
}

#[derive(Debug, Clone)]
pub struct EngineBudget {
    pub kind: AgentKind,
    pub logged_in: bool,
    /// Porcentaje mínimo restante entre las ventanas activas del plan (`0.0..=100.0`).
    pub remaining_pct: Option<f32>,
    pub copilot_free_remaining_pct: Option<f32>,
    pub opencode_connected_providers: Vec<String>,
    pub reset_summary: Option<String>,
    pub exhausted_or_cooldown: bool,
    pub(super) windows_by_model: Vec<PlanQuotaWindow>,
}

#[derive(Debug, Clone)]
pub struct CandidateModelInfo {
    pub kind: AgentKind,
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
    pub is_free_hint: bool,
    pub context_window: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct RoutingDecision {
    pub kind: AgentKind,
    pub model_id: String,
    pub label: String,
    pub effort: &'static str,
    pub task_class: TaskClass,
    pub cost_tier: CostTier,
    pub remaining_pct: Option<f32>,
    pub score: f32,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubagentRecommendation {
    pub role: &'static str,
    pub engine: &'static str,
    pub model: String,
    pub label: String,
    pub cost_tier: &'static str,
    pub engine_remaining_pct: Option<f32>,
    pub quality_score: f32,
    pub empirical_ms: u64,
    pub why: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ValueTier {
    SPlus,
    S,
    A,
    B,
    C,
    D,
    F,
    Unranked,
}

impl ValueTier {
    pub fn tag(self) -> &'static str {
        match self {
            Self::SPlus => "S+",
            Self::S => "S",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::F => "F",
            Self::Unranked => "Sin puesto",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelValueRank {
    pub kind: AgentKind,
    pub model_id: String,
    pub label: String,
    pub tier: ValueTier,
    pub cost_tier: CostTier,
    pub score: Option<f32>,
    pub note: String,
    pub measured_runs: u32,
    pub pass_runs: u32,
}

pub fn quota_label(remaining_pct: Option<f32>) -> String {
    remaining_pct.map_or_else(
        || "cuota sin verificar".into(),
        |pct| format!("{pct:.0}% libre"),
    )
}

#[derive(Debug, Clone, Serialize)]
pub struct BenchmarkRunOutcome {
    pub key: String,
    pub engine: String,
    pub model_id: String,
    pub label: String,
    pub latency_ms: u64,
    pub total_tokens: u64,
    pub passed: bool,
    pub score_pct: f32,
    pub preview: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskEstimate {
    pub class: TaskClass,
    pub score: u8,
    pub reason: &'static str,
}

/// Plan RLM-Cascade: borrador con modelo rápido/$0 y escalado al modelo insignia solo si falla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CascadePlan {
    pub draft_kind: AgentKind,
    pub draft_model: String,
    pub flagship_kind: AgentKind,
    pub flagship_model: String,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptOptimizeLanguage {
    KeepOriginal,
    English,
}

#[derive(Debug, Clone)]
pub struct PromptOptimizeOutcome {
    pub optimized: String,
    pub model_label: String,
    pub original_est_tokens: usize,
    pub optimized_est_tokens: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrchestrationTopology {
    /// Modo único por defecto para tareas secuenciales/dependientes.
    SingleAgent,
    /// Coordinador centralizado + verificador cruzado solo para subtareas paralelizables.
    CentralizedMultiAgent,
}

/// Compuerta de abstención previa a edición para detectar prompts demasiado ambiguos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AbstentionVerdict {
    Proceed,
    Abstain { reason: String, question: String },
}

/// Presupuesto dinámico de esfuerzo y pasos por turno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffortMode {
    ShortAnswer,
    Standard,
    HeroCall,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicEffortBudget {
    pub effort: &'static str,
    pub mode: EffortMode,
    pub max_tool_steps: u8,
    pub rationale: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct HandoffEstimate {
    pub context_tokens: u64,
    pub net_two_turns: u64,
    pub turns_to_recover: u64,
}

pub(super) fn clip_text(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}
