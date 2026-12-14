//! Matriz de recomendación de subagentes y selección automática por intención.

use chrono::Utc;
use orchestrator_core::AgentKind;

use crate::accounts::AccountTelemetry;
use crate::models::DiscoveredModel;

use super::assess::assess_model;
use super::benchmarks::model_key;
use super::budget::{compute_engine_budgets, recommend_for_class, recommend_model};
use super::classify::{classify_delegate_intent, classify_prompt_calibrated, detect_delegate_domain};
use super::types::{
    BenchmarkStore, CandidateModelInfo, DelegateIntent, SubagentRecommendation, TaskClass,
};

pub(super) fn baseline_subagent_candidates() -> Vec<CandidateModelInfo> {
    vec![
        CandidateModelInfo {
            kind: AgentKind::OpenCode,
            id: "opencode/deepseek-v4.1-flash-free".into(),
            label: "DeepSeek V4.1 Flash Free".into(),
            efforts: vec!["medium".into()],
            is_free_hint: true,
            context_window: Some(200_000),
        },
        CandidateModelInfo {
            kind: AgentKind::OpenCode,
            id: "opencode/big-pickle".into(),
            label: "Big Pickle Free".into(),
            efforts: vec!["medium".into()],
            is_free_hint: true,
            context_window: Some(200_000),
        },
        CandidateModelInfo {
            kind: AgentKind::OpenCode,
            id: "github-copilot/gpt-5-mini".into(),
            label: "GPT-5 Mini (Copilot)".into(),
            efforts: vec!["medium".into()],
            is_free_hint: true,
            context_window: Some(200_000),
        },
        CandidateModelInfo {
            kind: AgentKind::ClaudeCode,
            id: "claude-haiku-5-5".into(),
            label: "Haiku 5.5".into(),
            efforts: vec!["low".into(), "medium".into()],
            is_free_hint: false,
            context_window: Some(1_000_000),
        },
        CandidateModelInfo {
            kind: AgentKind::ClaudeCode,
            id: "claude-sonnet-5-5".into(),
            label: "Sonnet 5.5".into(),
            efforts: vec!["medium".into(), "high".into()],
            is_free_hint: false,
            context_window: Some(1_000_000),
        },
        CandidateModelInfo {
            kind: AgentKind::ClaudeCode,
            id: "claude-opus-5-5".into(),
            label: "Opus 5.5".into(),
            efforts: vec!["high".into()],
            is_free_hint: false,
            context_window: Some(1_000_000),
        },
        CandidateModelInfo {
            kind: AgentKind::CodexCli,
            id: "gpt-6.2-sol".into(),
            label: "GPT-6.2 Sol".into(),
            efforts: vec!["medium".into(), "high".into()],
            is_free_hint: false,
            context_window: Some(500_000),
        },
        CandidateModelInfo {
            kind: AgentKind::CodexCli,
            id: "gpt-6.2-astra".into(),
            label: "GPT-6.2 Astra".into(),
            efforts: vec!["high".into()],
            is_free_hint: false,
            context_window: Some(272_000),
        },
        CandidateModelInfo {
            kind: AgentKind::CodexCli,
            id: "gpt-6.1-terra".into(),
            label: "GPT-6.1 Terra".into(),
            efforts: vec!["medium".into(), "high".into()],
            is_free_hint: false,
            context_window: Some(500_000),
        },
        CandidateModelInfo {
            kind: AgentKind::Antigravity,
            id: "gemini-3.8-flash-medium".into(),
            label: "Gemini 3.8 Flash".into(),
            efforts: vec![],
            is_free_hint: false,
            context_window: Some(1_000_000),
        },
        CandidateModelInfo {
            kind: AgentKind::Antigravity,
            id: "gemini-4-neon-medium".into(),
            label: "Gemini 4 Neon".into(),
            efforts: vec![],
            is_free_hint: false,
            context_window: Some(1_000_000),
        },
        CandidateModelInfo {
            kind: AgentKind::Antigravity,
            id: "gemini-4-hydrogen-medium".into(),
            label: "Gemini 4 Hydrogen".into(),
            efforts: vec![],
            is_free_hint: false,
            context_window: Some(1_000_000),
        },
        CandidateModelInfo {
            kind: AgentKind::Antigravity,
            id: "gemini-4-argon-medium".into(),
            label: "Gemini 4 Argon".into(),
            efforts: vec![],
            is_free_hint: false,
            context_window: Some(1_000_000),
        },
    ]
}

pub(super) fn merge_discovered_candidates(discovered: &[DiscoveredModel]) -> Vec<CandidateModelInfo> {
    let baseline = baseline_subagent_candidates();
    let mut cands: Vec<CandidateModelInfo> = Vec::new();
    let push_discovered = |cands: &mut Vec<CandidateModelInfo>, dm: &DiscoveredModel| {
        if dm.id.is_empty() || dm.id.starts_with("opencode-go/") {
            return;
        }
        let concrete_id = crate::models::concrete_cli_model_id(dm, Some("medium"));
        if !cands
            .iter()
            .any(|c| c.kind == dm.kind && c.id.eq_ignore_ascii_case(&concrete_id))
        {
            cands.push(CandidateModelInfo {
                kind: dm.kind,
                id: concrete_id,
                label: dm.label.clone(),
                efforts: dm.efforts.clone(),
                is_free_hint: dm.is_free,
                context_window: dm.context_window,
            });
        }
    };

    for kind in [
        AgentKind::OpenCode,
        AgentKind::ClaudeCode,
        AgentKind::CodexCli,
        AgentKind::Antigravity,
    ] {
        if crate::models::has_authoritative_discovery(kind, discovered) {
            for dm in discovered.iter().filter(|dm| dm.kind == kind) {
                push_discovered(&mut cands, dm);
            }
        } else {
            cands.extend(baseline.iter().filter(|c| c.kind == kind).cloned());
            for dm in discovered.iter().filter(|dm| dm.kind == kind) {
                push_discovered(&mut cands, dm);
            }
        }
    }
    cands
}

/// Construye la matriz en vivo ponderada por cuota para orientar al orquestador y al usuario.
pub fn recommend_subagent_matrix(
    telemetry: &[Option<AccountTelemetry>; 4],
    benchmarks: &BenchmarkStore,
    discovered: &[DiscoveredModel],
) -> Vec<SubagentRecommendation> {
    let budgets = compute_engine_budgets(telemetry, [None, None, None, None]);
    let cands = merge_discovered_candidates(discovered);

    let roles = [
        (
            "Subtarea simple / lectura / resumen ($0 ahorro máximo)",
            "resume la función, lista archivos o responde duda simple",
        ),
        (
            "Código / edición / tests (equilibrio cuota + calidad)",
            "implementa una función o arregla un bug en un archivo Rust",
        ),
        (
            "Razonamiento profundo / arquitectura / revisión difícil",
            "audita arquitectura multi-archivo y deadlock complejo",
        ),
        (
            "Contexto gigante / multimodal / captura de pantalla",
            "analiza captura de pantalla de la UI y toda la carpeta",
        ),
    ];

    roles
        .iter()
        .filter_map(|(role, sample_prompt)| {
            let has_img = role.contains("multimodal");
            let dec = recommend_model(sample_prompt, has_img, &cands, &budgets, benchmarks, false)?;
            let key = model_key(dec.kind, &dec.model_id);
            let emp_ms = benchmarks
                .entries
                .get(&key)
                .map(|b| b.avg_latency_ms)
                .unwrap_or(0);
            Some(SubagentRecommendation {
                role,
                engine: dec.kind.executable_name(),
                model: dec.model_id,
                label: dec.label,
                cost_tier: dec.cost_tier.tag(),
                engine_remaining_pct: dec.remaining_pct,
                quality_score: dec.score,
                empirical_ms: emp_ms,
                why: dec.reason,
            })
        })
        .collect()
}

/// Elige un `(AgentKind, model_id, reason)` concreto para `cockpit_delegate_agent { engine: "auto" }`.
pub fn pick_auto_subagent(
    task: &str,
    telemetry: &[Option<AccountTelemetry>; 4],
    benchmarks: &BenchmarkStore,
    discovered: &[DiscoveredModel],
) -> Option<(AgentKind, String, String)> {
    pick_auto_subagent_for(task, false, telemetry, benchmarks, discovered)
}

/// Selector consciente de intención que separa búsqueda ligera, 3D, visión UI, revisión y creación.
pub fn pick_auto_subagent_for(
    task: &str,
    read_only: bool,
    telemetry: &[Option<AccountTelemetry>; 4],
    benchmarks: &BenchmarkStore,
    discovered: &[DiscoveredModel],
) -> Option<(AgentKind, String, String)> {
    let budgets = compute_engine_budgets(telemetry, [None, None, None, None]);
    let cands = merge_discovered_candidates(discovered);

    let mut intent = classify_delegate_intent(task, read_only);
    let (calibrated_class, decider_tag) = classify_prompt_calibrated(task, false);
    if intent == DelegateIntent::InfoSearch
        && matches!(
            calibrated_class,
            TaskClass::CodingMedium | TaskClass::DeepArchitecture
        )
    {
        intent = if read_only {
            DelegateIntent::CodeReviewPolish
        } else {
            DelegateIntent::CodeCreate
        };
    }
    let decider_suffix = decider_tag
        .map(|tag| format!(" · decider:{tag}"))
        .unwrap_or_default();
    let domain = detect_delegate_domain(task);
    let now = Utc::now();

    let chain: &[(AgentKind, &str, &str, TaskClass)] = match (intent, domain) {
        (DelegateIntent::Spatial3D, _) => &[
            (
                AgentKind::ClaudeCode,
                "opus-5-5",
                "Opus 5.5 (S+ 3D/Blender/Roblox)",
                TaskClass::DeepArchitecture,
            ),
            (
                AgentKind::CodexCli,
                "gpt-6.2-astra",
                "GPT-6.2 Astra (S+ 3D/CAD/math)",
                TaskClass::DeepArchitecture,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-carbon",
                "Gemini 4 Carbon (S+ 3D respaldo)",
                TaskClass::DeepArchitecture,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-neon",
                "Gemini 4 Neon (S- 3D respaldo)",
                TaskClass::DeepArchitecture,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-argon",
                "Gemini 4 Argon (S- 3D largo)",
                TaskClass::DeepArchitecture,
            ),
        ],
        (DelegateIntent::VisionUi, _) => &[
            (
                AgentKind::CodexCli,
                "gpt-6.1-terra",
                "GPT-6.1 Terra (S+ Visión/UI)",
                TaskClass::VisionOrMegaContext,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-neon",
                "Gemini 4 Neon (S Visión/UI)",
                TaskClass::VisionOrMegaContext,
            ),
            (
                AgentKind::ClaudeCode,
                "sonnet-5-5",
                "Sonnet 5.5 (S- UI/Frontend)",
                TaskClass::VisionOrMegaContext,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-hydrogen",
                "Gemini 4 Hydrogen (A UI rápida)",
                TaskClass::VisionOrMegaContext,
            ),
        ],
        (DelegateIntent::CodeCreate, "backend_arch") => &[
            (
                AgentKind::ClaudeCode,
                "opus-5-5",
                "Opus 5.5 (S+ arquitectura/concurrencia)",
                TaskClass::DeepArchitecture,
            ),
            (
                AgentKind::CodexCli,
                "gpt-6.2-astra",
                "GPT-6.2 Astra (S+ backend/debug difícil)",
                TaskClass::DeepArchitecture,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-neon",
                "Gemini 4 Neon (S arquitectura respaldo)",
                TaskClass::DeepArchitecture,
            ),
            (
                AgentKind::CodexCli,
                "gpt-6.2-sol",
                "GPT-6.2 Sol (S- backend equilibrado)",
                TaskClass::CodingMedium,
            ),
        ],
        (DelegateIntent::CodeCreate, "ui_frontend") => &[
            (
                AgentKind::ClaudeCode,
                "sonnet-5-5",
                "Sonnet 5.5 (S+ UI/Frontend/Diseño)",
                TaskClass::CodingMedium,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-neon",
                "Gemini 4 Neon (S UI/GPUI)",
                TaskClass::CodingMedium,
            ),
            (
                AgentKind::CodexCli,
                "gpt-6.1-terra",
                "GPT-6.1 Terra (S Frontend/Visual)",
                TaskClass::CodingMedium,
            ),
            (
                AgentKind::CodexCli,
                "gpt-6.2-sol",
                "GPT-6.2 Sol (S- código UI respaldo)",
                TaskClass::CodingMedium,
            ),
        ],
        (DelegateIntent::CodeReviewPolish, _) => &[
            (
                AgentKind::Antigravity,
                "gemini-4-neon",
                "Gemini 4 Neon (S auditoría/código · S+ valor)",
                TaskClass::CodingMedium,
            ),
            (
                AgentKind::ClaudeCode,
                "opus-5-5",
                "Opus 5.5 (S+ bugs difíciles)",
                TaskClass::DeepArchitecture,
            ),
            (
                AgentKind::CodexCli,
                "gpt-6.2-sol",
                "GPT-6.2 Sol (S- revisión diaria)",
                TaskClass::CodingMedium,
            ),
            (
                AgentKind::ClaudeCode,
                "sonnet-5-5",
                "Sonnet 5.5 (A+ revisión equilibrada)",
                TaskClass::CodingMedium,
            ),
        ],
        (DelegateIntent::CodeCreate, _) => &[
            (
                AgentKind::CodexCli,
                "gpt-6.2-sol",
                "GPT-6.2 Sol (S- código diario · S+ cuota)",
                TaskClass::CodingMedium,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-neon",
                "Gemini 4 Neon (S código single-pass)",
                TaskClass::CodingMedium,
            ),
            (
                AgentKind::ClaudeCode,
                "sonnet-5-5",
                "Sonnet 5.5 (A+ código + UI)",
                TaskClass::CodingMedium,
            ),
            (
                AgentKind::Antigravity,
                "gemini-4-hydrogen",
                "Gemini 4 Hydrogen (B+ rápido diario)",
                TaskClass::CodingMedium,
            ),
        ],
        (DelegateIntent::InfoSearch, _) => &[],
    };

    if !chain.is_empty() {
        let mut skipped: Vec<String> = Vec::new();
        for &(pref_kind, needle, rule_label, code_class) in chain {
            if let Some(pref) = cands
                .iter()
                .find(|c| c.kind == pref_kind && c.id.to_ascii_lowercase().contains(needle))
            {
                match assess_model(pref, code_class, &budgets, benchmarks, false, now) {
                    Ok(route) => {
                        let fallback_prefix = if skipped.is_empty() {
                            String::new()
                        } else {
                            format!("fallback tras {} -> ", skipped.join(", "))
                        };
                        let reason = format!(
                            "Categoría: {} · Regla: {}{} · {}{}",
                            intent.label_es(),
                            fallback_prefix,
                            rule_label,
                            route.reason,
                            decider_suffix
                        );
                        return Some((route.kind, route.model_id, reason));
                    }
                    Err(why) => skipped.push(format!("{rule_label} ({why})")),
                }
            } else {
                skipped.push(format!("{rule_label} (no en catálogo)"));
            }
        }

        let fallback_note = skipped
            .first()
            .cloned()
            .unwrap_or_else(|| "no disponible".into());
        let chosen_class = match calibrated_class {
            TaskClass::DeepArchitecture => TaskClass::DeepArchitecture,
            _ => TaskClass::CodingMedium,
        };
        if let Some(route) =
            recommend_for_class(chosen_class, &cands, &budgets, benchmarks, false, None)
        {
            let reason = format!(
                "Categoría: {} · Regla: fallback tras {} -> mejor modelo de código · {}{}",
                intent.label_es(),
                fallback_note,
                route.reason,
                decider_suffix
            );
            return Some((route.kind, route.model_id, reason));
        }
        return None;
    }

    recommend_for_class(TaskClass::Simple, &cands, &budgets, benchmarks, false, None).map(|route| {
        let reason = format!(
            "Categoría: {} · Regla: modelo ligero/búsqueda sin código · {}{}",
            intent.label_es(),
            route.reason,
            decider_suffix
        );
        (route.kind, route.model_id, reason)
    })
}
