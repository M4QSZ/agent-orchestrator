//! Tipos de datos de cuentas, cuotas por ventana, eventos de uso y resúmenes de telemetría.

/// Ventana de cuota de un plan (p. ej. 5 horas, 7 días o cuota mensual de Copilot).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PlanQuotaWindow {
    pub label: String,
    pub used_percent: f32,
    pub reset_label: Option<String>,
    pub reset_at_epoch: Option<i64>,
    pub window_minutes: Option<u32>,
}

/// Normaliza ventanas cuya fecha de reinicio (`reset_at_epoch`) ya venció respecto a `now_utc`.
/// Evita mostrar cuotas agotadas o desactualizadas tras haberse reiniciado el periodo.
pub fn normalize_expired_quota_windows(windows: &mut [PlanQuotaWindow], now_utc: i64) {
    for w in windows.iter_mut() {
        if let Some(reset_at) = w.reset_at_epoch
            && reset_at <= now_utc
        {
            w.used_percent = 0.0;
            w.reset_label = None;
            w.reset_at_epoch = None;
        }
    }
}

/// Estadísticas agregadas de tokens y costo para un modelo concreto.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ModelTokenStat {
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_tokens: u64,
    pub turns: u32,
    pub cost_usd: Option<f64>,
}

/// Acumulado histórico persistido por modelo en `usage_stats.json`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PersistedModelUsage {
    pub input: u64,
    pub output: u64,
    pub cache: u64,
    pub thinking: u64,
    pub cost: f64,
    pub has_cost: bool,
    pub turns: u32,
}

fn default_true() -> bool {
    true
}

/// Evento individual de ejecución de un turno registrado en `usage_events.jsonl`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UsageEvent {
    pub ts_utc: i64,
    pub model_key: String,
    pub input: u64,
    pub output: u64,
    pub cache: u64,
    #[serde(default)]
    pub thinking: u64,
    pub api_cost_usd: f64,
    #[serde(default)]
    pub is_free: bool,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default = "default_true")]
    pub succeeded: bool,
    #[serde(default)]
    pub undone: bool,
    #[serde(default)]
    pub steered: bool,
    #[serde(default)]
    pub task_category: Option<String>,
}

/// Ventana temporal seleccionable en el panel de uso y ahorro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsagePeriod {
    Hour,
    Day,
    Month,
    Year,
    All,
}

impl UsagePeriod {
    /// Etiqueta corta en español para la interfaz.
    pub fn label_es(self) -> &'static str {
        match self {
            Self::Hour => "Hora",
            Self::Day => "Día",
            Self::Month => "Mes",
            Self::Year => "Año",
            Self::All => "Total",
        }
    }

    /// Marca UTC mínima para filtrar eventos pertenecientes a este periodo.
    pub fn cutoff_utc(self, now_utc: i64) -> Option<i64> {
        match self {
            Self::Hour => Some(now_utc.saturating_sub(3_600)),
            Self::Day => Some(now_utc.saturating_sub(86_400)),
            Self::Month => Some(now_utc.saturating_sub(30 * 86_400)),
            Self::Year => Some(now_utc.saturating_sub(365 * 86_400)),
            Self::All => None,
        }
    }

    /// Prorratea el costo mensual de suscripciones al periodo consultado.
    pub fn prorated_plan_cost(self, monthly_plans_usd: f64) -> f64 {
        match self {
            Self::Hour => monthly_plans_usd / (30.0 * 24.0),
            Self::Day => monthly_plans_usd / 30.0,
            Self::Month => monthly_plans_usd,
            Self::Year => monthly_plans_usd * 12.0,
            Self::All => monthly_plans_usd,
        }
    }
}

/// Estado preciso de autenticación para distinguir refrescos pendientes o fallos
/// transitorios de un cierre de sesión o expiración real.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AuthState {
    Connected,
    TokenNeedsRefresh { refresh_valid_until: Option<i64> },
    SessionExpired,
    SignedOut,
    CliUnavailable,
    ProbeError { transient: bool, proxy_error: bool },
}

impl AuthState {
    /// Indica si el fallo/estado es transitorio y no debe degradar una sesión válida.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            Self::TokenNeedsRefresh { .. } | Self::ProbeError { transient: true, .. }
        )
    }

    /// Indica si la sesión puede seguir usándose (conectada, por refrescar o sonda transitoria).
    pub fn is_session_usable(&self) -> bool {
        matches!(
            self,
            Self::Connected
                | Self::TokenNeedsRefresh { .. }
                | Self::ProbeError { transient: true, .. }
        )
    }
}

/// Fila de desglose de uso por modelo dentro de un periodo.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct UsagePeriodModelRow {
    pub model_key: String,
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub cache: u64,
    #[serde(default)]
    pub thinking: u64,
    pub tokens: u64,
    pub turns: u32,
    pub api_cost_usd: f64,
    pub is_free: bool,
}

/// Fila de desglose de uso por proyecto dentro de un periodo.
#[derive(Debug, Clone, Default)]
pub struct UsageProjectRow {
    pub project: String,
    pub tokens: u64,
    pub turns: u32,
    pub api_cost_usd: f64,
}

/// Fila de desglose de uso por categoría de tarea dentro de un periodo.
#[derive(Debug, Clone, Default)]
pub struct UsageCategoryRow {
    pub category: String,
    pub tokens: u64,
    pub turns: u32,
    pub api_cost_usd: f64,
}

/// Resumen agregado de tokens, equivalencia API, ahorro por caché, latencias y consejos.
#[derive(Debug, Clone, Default)]
pub struct UsagePeriodSummary {
    pub total_tokens: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_tokens: u64,
    pub turns: u32,
    pub accepted_turns: u32,
    pub undone_turns: u32,
    pub steered_turns: u32,
    pub free_turns: u32,
    pub api_equivalent_usd: f64,
    pub cache_saved_usd: f64,
    pub prorated_sub_usd: f64,
    pub saved_usd: f64,
    pub roi_multiplier: f64,
    pub cost_per_accepted_usd: f64,
    pub pass_at_1_pct: f32,
    pub cache_hit_pct: f32,
    pub cache_drop_alert: bool,
    pub p50_latency_ms: u64,
    pub p95_latency_ms: u64,
    pub by_model: Vec<UsagePeriodModelRow>,
    pub by_project: Vec<UsageProjectRow>,
    pub by_category: Vec<UsageCategoryRow>,
    pub improvement_tips: Vec<String>,
    pub used_legacy_fallback: bool,
}

/// Instantánea compacta de uso y ahorro compartida entre equipos emparejados (`/v1/stats`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PeerStatsSnapshot {
    pub host: String,
    pub total_tokens: u64,
    pub turns: u32,
    pub api_equivalent_usd: f64,
    pub cache_saved_usd: f64,
    pub free_turns: u32,
}

/// Resultado de verificación rápida previa al envío sobre un motor de IA.
#[derive(Debug, Clone, Default)]
pub struct EnginePreflight {
    pub kind_label: &'static str,
    pub healthy: bool,
    pub reason: Option<String>,
}

/// Estado de sesión, plan, cuotas y uso reciente de una cuenta CLI.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AccountTelemetry {
    pub logged_in: bool,
    pub account_label: String,
    pub email: Option<String>,
    pub plan_label: Option<String>,
    pub providers: Vec<String>,
    pub windows: Vec<PlanQuotaWindow>,
    pub models_usage: Vec<ModelTokenStat>,
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_state: Option<AuthState>,
}
