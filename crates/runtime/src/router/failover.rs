//! Failover automático entre motores, circuit breaker por proveedor y selección de verificador cruzado.

use orchestrator_core::AgentKind;

use crate::accounts::AccountTelemetry;
use crate::models::DiscoveredModel;

use super::benchmarks::model_key;
use super::budget::{budget_for, compute_engine_budgets, recommend_for_class, recommend_model};
use super::classify::classify_prompt;
use super::subagents::baseline_subagent_candidates;
use super::types::{BenchmarkStore, CandidateModelInfo, TaskClass};

/// Devuelve `true` cuando un error del agente representa una caída recuperable de cuota,
/// autenticación o conexión donde el Hot Auto-Failover debe rescatar el turno en otro motor.
pub fn is_failover_trigger(err_text: &str) -> bool {
    if matches!(
        crate::diagnostics::classify_failure(err_text),
        crate::diagnostics::FailureKind::Credits | crate::diagnostics::FailureKind::Quota
    ) {
        return true;
    }
    let low = err_text.to_ascii_lowercase();
    low.contains("credits balance is too low")
        || low.contains("individual quota reached")
        || low.contains("quota exceeded")
        || low.contains("rate limit")
        || low.contains("429")
        || low.contains("overloaded")
        || low.contains("oauth session expired")
        || low.contains("failed to authenticate")
        || low.contains("unauthenticated")
        || low.contains("eligibility check failed")
        || low.contains("econnrefused")
        || low.contains("model unavailable")
        || low.contains("usage limit")
        || low.contains("out of extra usage")
}

/// Motores de suscripción (`Claude Code`, `Codex CLI` y `Antigravity`/Gemini).
/// Cuando uno de ellos falla o agota créditos, el rescate debe quedarse estrictamente
/// en otro motor de pago y nunca degradar el trabajo a un modelo gratuito (`OpenCode`).
pub(crate) fn is_paid_engine(kind: AgentKind) -> bool {
    matches!(
        kind,
        AgentKind::ClaudeCode | AgentKind::CodexCli | AgentKind::Antigravity
    )
}

/// Elige el mejor candidato sano `(AgentKind, model_id, label, reason)` estrictamente en otro motor.
pub fn pick_failover_candidate(
    failed_kind: AgentKind,
    prompt: &str,
    telemetry: &[Option<AccountTelemetry>; 4],
    benchmarks: &BenchmarkStore,
    discovered: &[DiscoveredModel],
) -> Option<(AgentKind, String, String, String)> {
    pick_failover_candidate_for_error(
        failed_kind,
        "",
        prompt,
        telemetry,
        [None, None, None, None],
        benchmarks,
        discovered,
    )
}

/// Igual que [`pick_failover_candidate`], añadiendo timestamps de cooldown activos por motor.
pub fn pick_failover_candidate_with_cooldowns(
    failed_kind: AgentKind,
    prompt: &str,
    telemetry: &[Option<AccountTelemetry>; 4],
    cooldown_until: [Option<i64>; 4],
    benchmarks: &BenchmarkStore,
    discovered: &[DiscoveredModel],
) -> Option<(AgentKind, String, String, String)> {
    pick_failover_candidate_for_error(
        failed_kind,
        "",
        prompt,
        telemetry,
        cooldown_until,
        benchmarks,
        discovered,
    )
}

/// Variante con el error original: si el motor fallido es de pago (`Claude`/`Codex`/`Antigravity`),
/// el failover solo permite otro motor de pago sano y capaz de código (nunca degrada a `OpenCode`
/// gratuito, evitando dañar trabajo en curso cuando no hay otro motor de pago disponible).
pub fn pick_failover_candidate_for_error(
    failed_kind: AgentKind,
    _err_text: &str,
    prompt: &str,
    telemetry: &[Option<AccountTelemetry>; 4],
    cooldown_until: [Option<i64>; 4],
    benchmarks: &BenchmarkStore,
    discovered: &[DiscoveredModel],
) -> Option<(AgentKind, String, String, String)> {
    let budgets = compute_engine_budgets(telemetry, cooldown_until);
    let require_paid = is_paid_engine(failed_kind);
    let mut cands = baseline_subagent_candidates();
    let has_discovered_oc = discovered.iter().any(|d| d.kind == AgentKind::OpenCode);
    for dm in discovered {
        if dm.id.starts_with("opencode-go/")
            || dm.id.starts_with("groq/")
            || dm.id.starts_with("openrouter/")
        {
            continue;
        }
        if !cands
            .iter()
            .any(|c| c.kind == dm.kind && c.id.eq_ignore_ascii_case(&dm.id))
        {
            cands.push(CandidateModelInfo {
                kind: dm.kind,
                id: dm.id.clone(),
                label: dm.label.clone(),
                efforts: dm.efforts.clone(),
                is_free_hint: dm.is_free,
                context_window: dm.context_window,
            });
        }
    }
    let filtered: Vec<CandidateModelInfo> = cands
        .into_iter()
        .filter(|c| {
            if c.kind == failed_kind
                || (require_paid && !is_paid_engine(c.kind))
                || c.id.starts_with("opencode-go/")
                || c.id.starts_with("groq/")
                || c.id.starts_with("openrouter/")
            {
                return false;
            }
            let slot = match c.kind {
                AgentKind::ClaudeCode => 0,
                AgentKind::CodexCli => 1,
                AgentKind::Antigravity => 2,
                AgentKind::OpenCode => 3,
            };
            if !crate::accounts::preflight_engine_health(c.kind, telemetry[slot].as_ref()).healthy {
                return false;
            }
            let budget = budget_for(&budgets, c.kind);
            if budget.exhausted_or_cooldown {
                return false;
            }
            if c.kind != AgentKind::OpenCode && !budget.logged_in {
                return false;
            }
            if c.kind == AgentKind::OpenCode && c.id.starts_with("github-copilot/") {
                let verified_copilot = budget
                    .opencode_connected_providers
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case("github-copilot"));
                let copilot_ok = budget
                    .copilot_free_remaining_pct
                    .is_none_or(|pct| pct > 2.0);
                let live_listed = !has_discovered_oc
                    || discovered
                        .iter()
                        .any(|d| d.kind == AgentKind::OpenCode && d.id.eq_ignore_ascii_case(&c.id));
                if !verified_copilot || !copilot_ok || !live_listed {
                    return false;
                }
            }
            let key = model_key(c.kind, &c.id);
            if benchmarks.entries.get(&key).is_some_and(|rec| {
                rec.last_error
                    .as_deref()
                    .is_some_and(|e| e.to_ascii_lowercase().contains("model unavailable"))
            }) {
                return false;
            }
            true
        })
        .collect();
    if filtered.is_empty() {
        return None;
    }
    let label_for = |pool: &[CandidateModelInfo], kind: AgentKind, id: &str| -> String {
        pool.iter()
            .find(|c| c.kind == kind && c.id == id)
            .map(|c| c.label.clone())
            .unwrap_or_else(|| id.to_owned())
    };
    if require_paid {
        let base_class = classify_prompt(prompt, false);
        let paid_class = match base_class {
            TaskClass::Simple => TaskClass::CodingMedium,
            other => other,
        };
        let picked = recommend_for_class(paid_class, &filtered, &budgets, benchmarks, false, None)
            .or_else(|| {
                (base_class == TaskClass::Simple)
                    .then(|| {
                        recommend_for_class(
                            TaskClass::Simple,
                            &filtered,
                            &budgets,
                            benchmarks,
                            false,
                            None,
                        )
                    })
                    .flatten()
            })?;
        let label = label_for(&filtered, picked.kind, &picked.model_id);
        return Some((
            picked.kind,
            picked.model_id,
            label,
            format!("{} · continuación en motor de pago", picked.reason),
        ));
    }
    if let Some(rec) = recommend_model(prompt, false, &filtered, &budgets, benchmarks, false) {
        let label = label_for(&filtered, rec.kind, &rec.model_id);
        return Some((rec.kind, rec.model_id, label, rec.reason));
    }
    let fb = filtered
        .iter()
        .find(|c| c.id.starts_with("opencode/"))
        .or_else(|| filtered.iter().find(|c| c.is_free_hint))
        .or(filtered.first())?;
    Some((
        fb.kind,
        fb.id.clone(),
        fb.label.clone(),
        "Respaldo automático tras fallo del motor primario".into(),
    ))
}

/// Selecciona un verificador de proveedor distinto al autor del parche.
pub fn pick_cross_provider_verifier(
    author: AgentKind,
    available: &[AgentKind],
) -> Option<AgentKind> {
    let preferred_order: &[AgentKind] = match author {
        AgentKind::ClaudeCode => &[
            AgentKind::CodexCli,
            AgentKind::Antigravity,
            AgentKind::OpenCode,
        ],
        AgentKind::CodexCli => &[
            AgentKind::ClaudeCode,
            AgentKind::Antigravity,
            AgentKind::OpenCode,
        ],
        AgentKind::Antigravity => &[
            AgentKind::ClaudeCode,
            AgentKind::CodexCli,
            AgentKind::OpenCode,
        ],
        AgentKind::OpenCode => &[
            AgentKind::Antigravity,
            AgentKind::CodexCli,
            AgentKind::ClaudeCode,
        ],
    };
    preferred_order
        .iter()
        .copied()
        .find(|cand| *cand != author && available.contains(cand) && !is_engine_circuit_open(*cand))
}

#[derive(Debug, Default)]
struct EngineBreakerEntry {
    consecutive_failures: u8,
    open_until_epoch: i64,
    last_reason: String,
}

fn breaker_store()
-> &'static std::sync::Mutex<std::collections::HashMap<AgentKind, EngineBreakerEntry>> {
    static STORE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<AgentKind, EngineBreakerEntry>>,
    > = std::sync::OnceLock::new();
    STORE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Registra un fallo del motor (`429`, rate limit, timeout, crash) y abre el circuit breaker.
pub fn record_engine_failure(kind: AgentKind, reason: &str, cooldown_secs: i64) {
    let now = chrono::Utc::now().timestamp();
    let low = reason.to_ascii_lowercase();
    let immediate = low.contains("429")
        || low.contains("rate limit")
        || low.contains("límite")
        || low.contains("quota")
        || low.contains("timeout");
    if let Ok(mut map) = breaker_store().lock() {
        let entry = map.entry(kind).or_default();
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        entry.last_reason = reason.chars().take(120).collect();
        if immediate || entry.consecutive_failures >= 2 {
            entry.open_until_epoch = now + cooldown_secs.clamp(30, 1800);
        }
    }
}

pub fn record_engine_success(kind: AgentKind) {
    if let Ok(mut map) = breaker_store().lock() {
        map.remove(&kind);
    }
}

pub fn is_engine_circuit_open(kind: AgentKind) -> bool {
    let now = chrono::Utc::now().timestamp();
    breaker_store()
        .lock()
        .ok()
        .and_then(|map| map.get(&kind).map(|e| e.open_until_epoch > now))
        .unwrap_or(false)
}

/// Elige el motor de respaldo más sano cuyo circuit breaker esté cerrado.
/// Si el motor fallido es de pago, solo considera otros motores de pago.
pub fn pick_failover_engine(failed: AgentKind, healthy: &[AgentKind]) -> Option<AgentKind> {
    if is_paid_engine(failed) {
        let paid_healthy: Vec<AgentKind> = healthy
            .iter()
            .copied()
            .filter(|k| is_paid_engine(*k))
            .collect();
        return pick_cross_provider_verifier(failed, &paid_healthy);
    }
    pick_cross_provider_verifier(failed, healthy)
}
