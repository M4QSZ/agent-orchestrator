//! Planificación y criterio de escalado RLM-Cascade (borrador barato -> verificación -> modelo insignia).

use chrono::Utc;
use orchestrator_core::AgentKind;

use crate::accounts::AccountTelemetry;
use crate::models::DiscoveredModel;

use super::assess::assess_model;
use super::budget::compute_engine_budgets;
use super::classify::classify_delegate_intent;
use super::subagents::merge_discovered_candidates;
use super::types::{BenchmarkStore, CascadePlan, DelegateIntent, TaskClass};

/// Construye un plan Draft -> Verify -> Escalate cuando el modelo insignia es de pago/pesado
/// y existe un modelo borrador rápido/$0 saludable disponible.
pub fn build_rlm_cascade_plan(
    task: &str,
    read_only: bool,
    flagship_kind: AgentKind,
    flagship_model: &str,
    telemetry: &[Option<AccountTelemetry>; 4],
    benchmarks: &BenchmarkStore,
    discovered: &[DiscoveredModel],
) -> Option<CascadePlan> {
    let intent = classify_delegate_intent(task, read_only);
    if matches!(intent, DelegateIntent::Spatial3D | DelegateIntent::VisionUi) {
        return None;
    }
    let lf = flagship_model.to_ascii_lowercase();
    if lf.ends_with("-free")
        || lf.contains(":free")
        || lf.contains("flash")
        || lf.contains("big-pickle")
    {
        return None;
    }
    let budgets = compute_engine_budgets(telemetry, [None, None, None, None]);
    let cands = merge_discovered_candidates(discovered);
    let now = Utc::now();
    let draft_chain: &[(AgentKind, &str)] = &[
        (AgentKind::OpenCode, "deepseek-v4.1-flash-free"),
        (AgentKind::Antigravity, "gemini-3.8-flash"),
        (AgentKind::OpenCode, "big-pickle"),
    ];
    for &(dk, needle) in draft_chain {
        if let Some(cand) = cands
            .iter()
            .find(|c| c.kind == dk && c.id.to_ascii_lowercase().contains(needle))
            && assess_model(cand, TaskClass::Simple, &budgets, benchmarks, false, now).is_ok()
        {
            if dk == flagship_kind && cand.id.eq_ignore_ascii_case(flagship_model) {
                continue;
            }
            return Some(CascadePlan {
                draft_kind: dk,
                draft_model: cand.id.clone(),
                flagship_kind,
                flagship_model: flagship_model.to_string(),
                reason: format!(
                    "RLM-Cascade: draft con {} → escala a {} solo si falla verificación",
                    cand.id, flagship_model
                ),
            });
        }
    }
    for cand in cands
        .iter()
        .filter(|c| c.kind == AgentKind::OpenCode && c.id.starts_with("opencode/") && c.is_free_hint)
    {
        if cand.kind == flagship_kind && cand.id.eq_ignore_ascii_case(flagship_model) {
            continue;
        }
        if assess_model(cand, TaskClass::Simple, &budgets, benchmarks, false, now).is_ok() {
            return Some(CascadePlan {
                draft_kind: cand.kind,
                draft_model: cand.id.clone(),
                flagship_kind,
                flagship_model: flagship_model.to_string(),
                reason: format!(
                    "RLM-Cascade: draft live con {} → escala a {} solo si falla verificación",
                    cand.id, flagship_model
                ),
            });
        }
    }
    None
}

/// Decide si una ejecución borrador debe escalar al modelo insignia.
/// Devuelve `None` si el borrador resolvió limpiamente la tarea.
pub fn should_escalate_cascade(
    ok: bool,
    output: &str,
    modified_files: &[String],
    read_only: bool,
    verify_failed: Option<&str>,
) -> Option<String> {
    if let Some(err) = verify_failed {
        return Some(format!("verificación falló: {err}"));
    }
    if !ok {
        return Some("draft terminó con error o salida vacía".into());
    }
    if !read_only && modified_files.is_empty() {
        return Some("tarea de edición sin archivos modificados".into());
    }
    let lower = output.to_ascii_lowercase();
    let blocker_markers = [
        "no pude",
        "no puedo completar",
        "bloqueado",
        "cannot complete",
        "unable to fix",
        "compilation failed",
    ];
    if let Some(marker) = blocker_markers.iter().find(|m| lower.contains(**m)) {
        return Some(format!("draft reportó bloqueo (`{marker}`)"));
    }
    None
}
