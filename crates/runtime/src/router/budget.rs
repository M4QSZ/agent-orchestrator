//! Cálculo de presupuestos de cuota en vivo, pacing continuo y selección automática de modelo.

use chrono::Utc;
use orchestrator_core::AgentKind;

use crate::accounts::{AccountTelemetry, PlanQuotaWindow, claude_quota_windows_for_model};

use super::assess::assess_model;
use super::benchmarks::{classify_cost_tier, model_key};
use super::classify::classify_prompt;
use super::types::{
    BenchmarkStore, CandidateModelInfo, CostTier, EngineBudget, ModelValueRank, RoutingDecision,
    StickyCacheHint, TaskClass, ValueTier,
};

/// Deriva el porcentaje libre real de cada motor CLI a partir de la telemetría y cooldowns.
pub fn compute_engine_budgets(
    telemetry: &[Option<AccountTelemetry>; 4],
    cooldown_until: [Option<i64>; 4],
) -> [EngineBudget; 4] {
    let now = Utc::now().timestamp();
    let kinds = [
        AgentKind::ClaudeCode,
        AgentKind::CodexCli,
        AgentKind::Antigravity,
        AgentKind::OpenCode,
    ];
    std::array::from_fn(|ix| {
        let kind = kinds[ix];
        let tel = telemetry[ix].as_ref();
        let logged_in = tel.is_some_and(|t| t.logged_in);
        let in_cooldown = cooldown_until[ix].is_some_and(|ts| ts > now);

        let mut remaining_pct = None;
        let mut copilot_free_rem = None;
        let mut opencode_provs = Vec::new();
        let mut reset_summary = None;

        if let Some(t) = tel {
            if kind == AgentKind::OpenCode {
                opencode_provs = t.providers.clone();
                let mut cop_min: Option<f32> = None;
                for w in &t.windows {
                    let rem = (100.0 - w.used_percent).clamp(0.0, 100.0);
                    if w.label.to_ascii_lowercase().contains("copilot") {
                        cop_min = Some(cop_min.map_or(rem, |prev| prev.min(rem)));
                    }
                    if reset_summary.is_none() {
                        reset_summary = w.reset_label.clone();
                    }
                }
                copilot_free_rem = cop_min;
            } else if kind != AgentKind::Antigravity {
                let mut min_rem = 100.0f32;
                let mut saw_win = false;
                let windows: Vec<_> = if kind == AgentKind::ClaudeCode {
                    claude_quota_windows_for_model(&t.windows, "").collect()
                } else {
                    t.windows.iter().collect()
                };
                for w in windows {
                    let rem = (100.0 - w.used_percent).clamp(0.0, 100.0);
                    if !saw_win || rem < min_rem {
                        min_rem = rem;
                        reset_summary = w.reset_label.clone();
                        saw_win = true;
                    }
                }
                if saw_win {
                    remaining_pct = Some(min_rem);
                }
            }
        }

        let exhausted = in_cooldown || remaining_pct.is_some_and(|pct| pct <= 2.0);
        if in_cooldown {
            remaining_pct = Some(0.0);
        }

        EngineBudget {
            kind,
            logged_in,
            remaining_pct,
            copilot_free_remaining_pct: copilot_free_rem,
            opencode_connected_providers: opencode_provs,
            reset_summary,
            exhausted_or_cooldown: exhausted,
            windows_by_model: tel.map_or_else(Vec::new, |account| account.windows.clone()),
        }
    })
}

pub(super) fn budget_for(budgets: &[EngineBudget; 4], kind: AgentKind) -> &EngineBudget {
    let ix = match kind {
        AgentKind::ClaudeCode => 0,
        AgentKind::CodexCli => 1,
        AgentKind::Antigravity => 2,
        AgentKind::OpenCode => 3,
    };
    &budgets[ix]
}

/// Elige la mejor ruta de respaldo en otro motor distinto cuando `failed_kind` agota su cuota.
/// Si el motor fallido es de pago (`Claude`/`Codex`/`Antigravity`), jamás degrada a `OpenCode` gratis.
pub fn pick_quota_failover_route(
    failed_kind: AgentKind,
    prompt: &str,
    has_images: bool,
    candidates: &[CandidateModelInfo],
    budgets: &[EngineBudget; 4],
    benchmarks: &BenchmarkStore,
) -> Option<RoutingDecision> {
    let require_paid = super::failover::is_paid_engine(failed_kind);
    let filtered: Vec<CandidateModelInfo> = candidates
        .iter()
        .filter(|c| {
            c.kind != failed_kind && (!require_paid || super::failover::is_paid_engine(c.kind))
        })
        .cloned()
        .collect();
    let raw_class = classify_prompt(prompt, has_images);
    let task_class = if require_paid && raw_class == TaskClass::Simple {
        TaskClass::CodingMedium
    } else {
        raw_class
    };
    recommend_for_class(task_class, &filtered, budgets, benchmarks, false, None).or_else(|| {
        (require_paid && raw_class == TaskClass::Simple)
            .then(|| {
                recommend_for_class(
                    TaskClass::Simple,
                    &filtered,
                    budgets,
                    benchmarks,
                    false,
                    None,
                )
            })
            .flatten()
    })
}

/// Selecciona el mejor modelo concreto para el prompt y las cuotas vivas actuales.
pub fn recommend_model(
    prompt: &str,
    has_images: bool,
    candidates: &[CandidateModelInfo],
    budgets: &[EngineBudget; 4],
    benchmarks: &BenchmarkStore,
    allow_go: bool,
) -> Option<RoutingDecision> {
    recommend_model_with_stickiness(
        prompt,
        has_images,
        candidates,
        budgets,
        benchmarks,
        allow_go,
        None,
    )
}

/// Igual que [`recommend_model`], añadiendo histéresis de caché KV para no cambiar de motor
/// por diferencias mínimas cuando ya hay >=8k tokens cacheados y cuota sana (>15%).
pub fn recommend_model_with_stickiness(
    prompt: &str,
    has_images: bool,
    candidates: &[CandidateModelInfo],
    budgets: &[EngineBudget; 4],
    benchmarks: &BenchmarkStore,
    allow_go: bool,
    sticky: Option<StickyCacheHint>,
) -> Option<RoutingDecision> {
    let task_class = classify_prompt(prompt, has_images);
    recommend_for_class(task_class, candidates, budgets, benchmarks, allow_go, sticky)
}

/// Recomendación en modo profundo (ritmo "Profundo" del Modo Simple).
pub fn recommend_model_deep(
    has_images: bool,
    candidates: &[CandidateModelInfo],
    budgets: &[EngineBudget; 4],
    benchmarks: &BenchmarkStore,
    allow_go: bool,
    sticky: Option<StickyCacheHint>,
) -> Option<RoutingDecision> {
    let task_class = if has_images {
        TaskClass::VisionOrMegaContext
    } else {
        TaskClass::DeepArchitecture
    };
    recommend_for_class(task_class, candidates, budgets, benchmarks, allow_go, sticky)
}

pub(super) fn recommend_for_class(
    task_class: TaskClass,
    candidates: &[CandidateModelInfo],
    budgets: &[EngineBudget; 4],
    benchmarks: &BenchmarkStore,
    allow_go: bool,
    sticky: Option<StickyCacheHint>,
) -> Option<RoutingDecision> {
    let now = Utc::now();
    candidates
        .iter()
        .filter_map(|candidate| {
            let mut dec =
                assess_model(candidate, task_class, budgets, benchmarks, allow_go, now).ok()?;
            let effective_rem = dec
                .remaining_pct
                .or(budget_for(budgets, dec.kind).remaining_pct);
            if let Some(hint) = sticky
                && hint.kind == dec.kind
                && hint.cached_tokens >= 8_000
                && effective_rem.is_none_or(|pct| pct > 15.0)
            {
                let ratio = ((hint.cached_tokens.saturating_sub(8_000)) as f32 / 56_000.0)
                    .clamp(0.0, 1.0);
                let bonus = 4.0 + ratio * 4.0;
                dec.score += bonus;
                dec.reason
                    .push_str(&format!(" · caché caliente ({}k)", hint.cached_tokens / 1_000));
            }
            Some(dec)
        })
        .max_by(|left, right| {
            left.score
                .total_cmp(&right.score)
                .then_with(|| right.model_id.cmp(&left.model_id))
        })
}

/// Ordena cada candidato usando la misma puntuación de Modo Auto, manteniendo visibles los no elegibles.
pub fn rank_model_values(
    task_class: TaskClass,
    candidates: &[CandidateModelInfo],
    budgets: &[EngineBudget; 4],
    benchmarks: &BenchmarkStore,
) -> Vec<ModelValueRank> {
    let now = Utc::now();
    let mut rows: Vec<_> = candidates
        .iter()
        .filter(|candidate| !candidate.id.trim().is_empty())
        .map(|candidate| {
            let record = benchmarks
                .entries
                .get(&model_key(candidate.kind, &candidate.id));
            let (score, note) =
                match assess_model(candidate, task_class, budgets, benchmarks, false, now) {
                    Ok(decision) => (Some(decision.score), decision.reason),
                    Err(reason) => (None, reason.to_owned()),
                };
            ModelValueRank {
                kind: candidate.kind,
                model_id: candidate.id.clone(),
                label: candidate.label.clone(),
                tier: ValueTier::Unranked,
                cost_tier: classify_cost_tier(candidate.kind, &candidate.id, candidate.is_free_hint),
                score,
                note,
                measured_runs: record.map_or(0, |entry| entry.measured_runs),
                pass_runs: record.map_or(0, |entry| entry.pass_runs),
            }
        })
        .collect();
    rows.sort_by(|a, b| match (a.score, b.score) {
        (Some(a_score), Some(b_score)) => b_score
            .total_cmp(&a_score)
            .then_with(|| a.model_id.cmp(&b.model_id)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.model_id.cmp(&b.model_id),
    });
    if let Some(best) = rows.first().and_then(|row| row.score) {
        for row in &mut rows {
            if let Some(score) = row.score {
                let gap = best - score;
                row.tier = if gap <= 4.0
                    && row.measured_runs >= 3
                    && u64::from(row.pass_runs) * 4 >= u64::from(row.measured_runs) * 3
                {
                    ValueTier::SPlus
                } else if gap <= 10.0 {
                    ValueTier::S
                } else if gap <= 18.0 {
                    ValueTier::A
                } else if gap <= 28.0 {
                    ValueTier::B
                } else if gap <= 40.0 {
                    ValueTier::C
                } else {
                    ValueTier::D
                };
            } else if row.cost_tier == CostTier::GoInactive
                || row.model_id.to_ascii_lowercase().starts_with("groq/")
            {
                row.tier = ValueTier::F;
            }
        }
    }
    rows
}

/// Curva continua de ritmo de consumo de cuota (burn-rate + "use-it-or-lose-it").
pub(crate) fn quota_pacing_weight(
    remaining_pct: Option<f32>,
    bottleneck: Option<&PlanQuotaWindow>,
    now_epoch: i64,
) -> f32 {
    let Some(pct) = remaining_pct else {
        return 0.0;
    };
    let pct = pct.clamp(0.0, 100.0);
    let base = if pct <= 15.0 {
        -52.0 + (pct / 15.0) * 28.0
    } else if pct <= 40.0 {
        -24.0 + ((pct - 15.0) / 25.0) * 26.0
    } else {
        2.0 + ((pct - 40.0) / 60.0) * 10.0
    };

    let Some(reset_epoch) = bottleneck.and_then(|w| w.reset_at_epoch) else {
        return base;
    };
    let secs_left = reset_epoch - now_epoch;
    if secs_left <= 0 {
        return base;
    }
    let mins_left = secs_left as f32 / 60.0;

    if mins_left <= 45.0 && pct >= 12.0 {
        let urgency = ((45.0 - mins_left) / 45.0).clamp(0.0, 1.0);
        let surplus = ((pct - 10.0) / 40.0).clamp(0.0, 1.0);
        let softened_base = if pct >= 15.0 && mins_left <= 30.0 {
            base.max(0.0)
        } else {
            base.max(-6.0)
        };
        let bonus = 6.0 + 18.0 * urgency * surplus;
        return (softened_base + bonus).clamp(-56.0, 28.0);
    }

    if let Some(window_mins) = bottleneck.and_then(|w| w.window_minutes).filter(|&m| m > 0) {
        let window_mins = window_mins as f32;
        if mins_left < window_mins {
            let time_left_pct = (mins_left / window_mins * 100.0).clamp(1.0, 100.0);
            let pace_delta = pct - time_left_pct;
            let pacing_adj = (pace_delta * 0.25).clamp(-18.0, 8.0);
            return (base + pacing_adj).clamp(-56.0, 28.0);
        }
    }

    base
}
