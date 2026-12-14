//! Evaluación individual de cada modelo candidato frente a cuotas, fiabilidad empírica y clase de tarea.

use chrono::Utc;
use orchestrator_core::AgentKind;

use crate::accounts::{PlanQuotaWindow, agy_quota_windows_for_model, claude_quota_windows_for_model};

use super::benchmarks::{classify_cost_tier, heuristic_baseline, task_class_storage_key};
use super::budget::{budget_for, quota_pacing_weight};
use super::classify::classify_model_role;
use super::types::{
    BenchmarkStore, CandidateModelInfo, CostTier, EngineBudget, ModelRole, RoutingDecision,
    TaskClass, quota_label,
};

fn pick_bottleneck<'a>(
    iter: impl Iterator<Item = &'a PlanQuotaWindow>,
) -> Option<&'a PlanQuotaWindow> {
    iter.min_by(|a, b| {
        let rem_a = (100.0 - a.used_percent).clamp(0.0, 100.0);
        let rem_b = (100.0 - b.used_percent).clamp(0.0, 100.0);
        rem_a.total_cmp(&rem_b)
    })
}

pub(super) fn assess_model(
    candidate: &CandidateModelInfo,
    task_class: TaskClass,
    budgets: &[EngineBudget; 4],
    benchmarks: &BenchmarkStore,
    allow_go: bool,
    now: chrono::DateTime<Utc>,
) -> Result<RoutingDecision, &'static str> {
    if candidate.id.trim().is_empty() {
        return Err("Selector Auto");
    }
    let tier = classify_cost_tier(candidate.kind, &candidate.id, candidate.is_free_hint);
    if tier == CostTier::GoInactive && !allow_go {
        return Err("Plan OpenCode Go desactivado en Auto");
    }
    if tier == CostTier::UnverifiedApi
        || (candidate.kind == AgentKind::OpenCode && tier == CostTier::Subscription)
    {
        return Err("Compra o cuota de API sin verificar · selección manual");
    }
    if candidate.id.starts_with("openrouter/") || candidate.id.starts_with("groq/") {
        return Err("API externa (OpenRouter/Groq) excluida de Auto · selección manual");
    }
    if matches!(
        task_class,
        TaskClass::CodingMedium | TaskClass::DeepArchitecture
    ) && classify_model_role(candidate.kind, &candidate.id) == ModelRole::InfoOnly
    {
        return Err("Solo búsqueda/info en línea · no apto para código en Auto");
    }

    let budget = budget_for(budgets, candidate.kind);
    if budget.exhausted_or_cooldown {
        return Err("Cuota agotada o esperando reinicio");
    }
    if candidate.kind != AgentKind::OpenCode && !budget.logged_in {
        return Err("Cuenta del motor sin verificar");
    }

    let mut remaining_pct = budget.remaining_pct;
    let mut bottleneck_window: Option<&PlanQuotaWindow> = None;
    if candidate.kind == AgentKind::Antigravity {
        bottleneck_window = pick_bottleneck(agy_quota_windows_for_model(
            &budget.windows_by_model,
            &candidate.id,
        ));
        remaining_pct = bottleneck_window.map(|w| (100.0 - w.used_percent).clamp(0.0, 100.0));
    } else if candidate.kind == AgentKind::ClaudeCode {
        bottleneck_window = pick_bottleneck(claude_quota_windows_for_model(
            &budget.windows_by_model,
            &candidate.id,
        ));
        remaining_pct = bottleneck_window.map(|w| (100.0 - w.used_percent).clamp(0.0, 100.0));
    } else if candidate.kind == AgentKind::CodexCli {
        bottleneck_window = pick_bottleneck(budget.windows_by_model.iter());
        if let Some(w) = bottleneck_window {
            remaining_pct = Some((100.0 - w.used_percent).clamp(0.0, 100.0));
        }
    } else if candidate.kind == AgentKind::OpenCode {
        let has_provider = |name: &str| {
            budget
                .opencode_connected_providers
                .iter()
                .any(|p| p.eq_ignore_ascii_case(name))
        };
        if let Some((provider, _)) = candidate.id.split_once('/') {
            if provider == "github-copilot" {
                remaining_pct = budget.copilot_free_remaining_pct;
                if remaining_pct.is_none() && !has_provider(provider) {
                    return Err("Copilot sin conexión verificada");
                }
            } else if provider != "opencode" && !has_provider(provider) {
                return Err("Proveedor sin conexión verificada");
            }
        }
    }
    if remaining_pct.is_some_and(|pct| pct <= 2.0) {
        return Err("Cuota de la ruta agotada o casi agotada");
    }

    let baseline = heuristic_baseline(
        candidate.kind,
        &candidate.id,
        &candidate.label,
        candidate.is_free_hint,
        candidate.context_window,
    );
    let record = benchmarks.entries.get(&baseline.key);
    let mut reliability = -6.0;
    let mut latency = 0.0;
    let mut error = 0.0;
    let mut evidence = "sin medición local".to_owned();
    if let Some(record) = record.filter(|entry| entry.measured_runs > 0) {
        let runs = record.measured_runs as f32;
        let global_rate = (record.pass_runs.min(record.measured_runs) as f32 + 3.0) / (runs + 4.0);
        let rate = match record.by_task.get(task_class_storage_key(task_class)) {
            Some(ts) if ts.measured_runs >= 2 => ts.ema_pass_rate * 0.6 + global_rate * 0.4,
            _ => global_rate,
        };
        reliability =
            ((rate - 0.75) * 55.0).clamp(-35.0, 12.0) + record.pass_runs.min(3) as f32 * 2.0;
        if record.avg_latency_ms > 0
            && matches!(task_class, TaskClass::Simple | TaskClass::CodingMedium)
        {
            let latency_ratio = (record.avg_latency_ms as f32 + 1000.0) / 10_000.0;
            latency = (-latency_ratio.ln() * 6.0).clamp(-12.0, 4.0) * runs / (runs + 4.0);
        }
        evidence = format!(
            "{}/{} intentos completados",
            record.pass_runs, record.measured_runs
        );
        if let Some(last_error) = &record.last_error {
            let tested = record
                .last_tested_iso
                .as_deref()
                .and_then(|stamp| {
                    chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H:%M").ok()
                })
                .map(|stamp| stamp.and_utc());
            let failure = crate::diagnostics::classify_failure(last_error);
            let cool_until = tested.and_then(|tested| {
                crate::workspace_state::parse_rate_limit_resume_utc_at(last_error, &[], tested)
                    .map(|(seconds, _)| seconds)
            });
            if cool_until.is_some_and(|until| now.timestamp() < until) {
                return Err("Límite temporal comunicado por el proveedor");
            }
            let age_minutes = tested.map(|tested| now.signed_duration_since(tested).num_minutes());
            if last_error
                .to_ascii_lowercase()
                .contains("model unavailable")
                && (record.pass_runs == 0 || age_minutes.is_none_or(|minutes| minutes < 24 * 60))
            {
                return Err("Modelo no disponible en el último intento · revalidar en Comparativa Real");
            }
            if age_minutes.is_some_and(|minutes| minutes < 30) {
                use crate::diagnostics::FailureKind;
                if matches!(
                    failure,
                    FailureKind::Access | FailureKind::Credits | FailureKind::Region
                ) {
                    return Err("Proveedor rechazó esta ruta en el último intento");
                }
                error = if last_error.contains("Cancelled a request for input") {
                    -2.0
                } else {
                    -12.0
                };
            }
        }
    }

    let quota_weight = quota_pacing_weight(remaining_pct, bottleneck_window, now.timestamp());
    let id_low = candidate.id.to_ascii_lowercase();
    let superseded_penalty = if id_low.contains("gpt-6.1-sol")
        || id_low.contains("gpt-6-sol")
        || id_low.contains("gpt-5.6-sol")
        || id_low.contains("gpt-6-astra")
        || id_low.contains("opus-4-8")
        || id_low.contains("gemini-2.5-pro")
        || id_low.contains("gemini-3.1-pro")
    {
        -12.0
    } else {
        0.0
    };
    let (code, reasoning, speed) = (
        baseline.coding_score,
        baseline.reasoning_score,
        baseline.speed_score,
    );
    let base = match task_class {
        TaskClass::Simple => {
            let cost = match tier {
                CostTier::Free => 42.0,
                CostTier::UltraLow => 24.0,
                _ => -16.0,
            };
            speed * 0.55 + code * 0.25 + cost
        }
        TaskClass::CodingMedium => {
            let cost = match tier {
                CostTier::Free => 15.0,
                CostTier::UltraLow => 10.0,
                _ => 0.0,
            };
            let fast_strong_bonus = if code >= 88.0 && speed >= 80.0 {
                2.0
            } else {
                0.0
            };
            code * 0.72 + speed * 0.18 + cost + fast_strong_bonus
        }
        TaskClass::DeepArchitecture => {
            let flagship = if reasoning >= 92.0 || code >= 93.0 {
                16.0
            } else {
                0.0
            };
            reasoning * 0.52 + code * 0.48 + flagship
        }
        TaskClass::VisionOrMegaContext => {
            let vision = if baseline.vision_capable { 28.0 } else { -70.0 };
            let context = if baseline.context_k >= 900 { 16.0 } else { 0.0 };
            let info_only_penalty =
                if classify_model_role(candidate.kind, &candidate.id) == ModelRole::InfoOnly {
                    -14.0
                } else {
                    0.0
                };
            code * 0.55 + reasoning * 0.30 + vision + context + info_only_penalty
        }
    };
    Ok(RoutingDecision {
        kind: candidate.kind,
        model_id: candidate.id.clone(),
        label: candidate.label.clone(),
        effort: task_class.effort_hint(),
        task_class,
        cost_tier: tier,
        remaining_pct,
        score: base + quota_weight + reliability + latency + error + superseded_penalty,
        reason: format!(
            "{} · {} · {} · {evidence}",
            task_class.label_es(),
            tier.tag(),
            quota_label(remaining_pct)
        ),
    })
}
