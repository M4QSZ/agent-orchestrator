//! Tipos base del catálogo y resolución de modelos activos + niveles de esfuerzo por motor.

use orchestrator_core::AgentKind;
use orchestrator_runtime::models::{CustomModel, DiscoveredModel};

use super::models_data::MODELS;

/// Entrada estática de un modelo predefinido en el selector de Cockpit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelChoice {
    pub kind: AgentKind,
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub efforts: &'static [&'static str],
}

/// Modelo activo unificado (predefinido, autodescubierto en vivo o personalizado por el usuario).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveModel {
    pub kind: AgentKind,
    pub id: String,
    pub label: String,
    pub hint: String,
    pub efforts: Vec<String>,
    pub is_custom: bool,
    pub is_discovered: bool,
    pub is_free_hint: bool,
    pub context_window: Option<u64>,
}

/// Devuelve los modelos predefinidos combinados con los modelos personalizados.
#[allow(dead_code)]
pub fn all_models(custom: &[CustomModel]) -> Vec<ActiveModel> {
    all_models_with_discovered(custom, &[])
}

/// Fusiona el catálogo estático, los modelos descubiertos en vivo y los personalizados sin duplicados.
pub fn all_models_with_discovered(
    custom: &[CustomModel],
    discovered: &[DiscoveredModel],
) -> Vec<ActiveModel> {
    let mut out: Vec<ActiveModel> = MODELS
        .iter()
        .map(|m| ActiveModel {
            kind: m.kind,
            id: m.id.to_string(),
            label: m.label.to_string(),
            hint: m.hint.to_string(),
            efforts: m.efforts.iter().map(|s| (*s).to_string()).collect(),
            is_custom: false,
            is_discovered: false,
            is_free_hint: m.id.ends_with(":free")
                || m.id.ends_with("-free")
                || m.id.ends_with("big-pickle")
                || m.id.starts_with("github-copilot/gpt-5-mini")
                || m.id.starts_with("github-copilot/gpt-4.1")
                || m.id.starts_with("github-copilot/gpt-5.4-nano")
                || m.id.starts_with("groq/"),
            context_window: None,
        })
        .collect();

    for dm in discovered {
        if out
            .iter()
            .any(|existing| existing.kind == dm.kind && existing.id.eq_ignore_ascii_case(&dm.id))
        {
            continue;
        }
        out.push(ActiveModel {
            kind: dm.kind,
            id: dm.id.clone(),
            label: dm.label.clone(),
            hint: if dm.hint.is_empty() {
                "Detectado live".into()
            } else {
                dm.hint.clone()
            },
            efforts: dm.efforts.clone(),
            is_custom: false,
            is_discovered: true,
            is_free_hint: dm.is_free,
            context_window: dm.context_window,
        });
    }

    for cm in custom {
        if out
            .iter()
            .any(|existing| existing.kind == cm.kind && existing.id.eq_ignore_ascii_case(&cm.id))
        {
            continue;
        }
        let efforts: Vec<String> = match cm.kind {
            AgentKind::CodexCli => vec![
                "low".into(),
                "medium".into(),
                "high".into(),
                "xhigh".into(),
                "max".into(),
            ],
            AgentKind::ClaudeCode => vec!["low".into(), "medium".into(), "high".into(), "max".into()],
            AgentKind::Antigravity => {
                vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()]
            }
            AgentKind::OpenCode => vec!["low".into(), "medium".into(), "high".into()],
        };
        out.push(ActiveModel {
            kind: cm.kind,
            id: cm.id.clone(),
            label: cm.label.clone(),
            hint: if cm.hint.is_empty() {
                "Personalizado".into()
            } else {
                cm.hint.clone()
            },
            efforts,
            is_custom: true,
            is_discovered: false,
            is_free_hint: cm.id.ends_with(":free") || cm.id.ends_with("-free"),
            context_window: None,
        });
    }
    out
}

/// Resuelve el par `(model_id, effort)` exacto que espera cada CLI para un `ActiveModel`.
pub fn resolve_active_model(
    model: &ActiveModel,
    effort: Option<&'static str>,
) -> (Option<String>, Option<String>) {
    if model.kind == AgentKind::Antigravity {
        if model.id.is_empty() {
            let mapped = effort.map(|e| if e == "max" { "xhigh" } else { e }.to_string());
            return (None, mapped);
        }
        if model.id.to_ascii_lowercase().contains("orchestrator") {
            return (Some(model.id.clone()), None);
        }
        if model.efforts.is_empty() {
            return (Some(model.id.clone()), None);
        }
        let want_rank = match effort {
            Some("low") => 0,
            Some("medium") | None => 1,
            Some("high") => 2,
            _ => 3,
        };
        let ordered = ["low", "medium", "high", "xhigh"];
        let suffix = ordered
            .iter()
            .enumerate()
            .rev()
            .find(|(i, s)| *i <= want_rank && model.efforts.iter().any(|e| e == *s))
            .or_else(|| {
                ordered
                    .iter()
                    .enumerate()
                    .find(|(_, s)| model.efforts.iter().any(|e| e == *s))
            })
            .map(|(_, s)| *s)
            .unwrap_or("medium");
        return (Some(format!("{}-{suffix}", model.id)), None);
    }

    let id = (!model.id.is_empty()).then(|| model.id.clone());
    let eff = effort.map(|e| {
        if model.efforts.iter().any(|x| x == e) {
            e.to_string()
        } else if e == "max" && model.efforts.iter().any(|x| x == "high") {
            "high".to_string()
        } else {
            model
                .efforts
                .last()
                .map(String::as_str)
                .unwrap_or(e)
                .to_string()
        }
    });
    (id, eff)
}

/// Versión estática de resolución `(model_id, effort)` sobre `ModelChoice`.
#[allow(dead_code)]
pub fn resolve_model_and_effort(
    model: &ModelChoice,
    effort: Option<&'static str>,
) -> (Option<String>, Option<String>) {
    if model.kind == AgentKind::Antigravity {
        if model.id.is_empty() {
            let mapped = effort.map(|e| if e == "max" { "xhigh" } else { e }.to_string());
            return (None, mapped);
        }
        let want_rank = match effort {
            Some("low") => 0,
            Some("medium") | None => 1,
            Some("high") => 2,
            _ => 3,
        };
        let ordered = ["low", "medium", "high", "xhigh"];
        let suffix = ordered
            .iter()
            .enumerate()
            .rev()
            .find(|(i, s)| *i <= want_rank && model.efforts.contains(s))
            .or_else(|| {
                ordered
                    .iter()
                    .enumerate()
                    .find(|(_, s)| model.efforts.contains(s))
            })
            .map(|(_, s)| *s)
            .unwrap_or("medium");
        return (Some(format!("{}-{suffix}", model.id)), None);
    }

    let id = (!model.id.is_empty()).then(|| model.id.to_string());
    let eff = effort.map(|e| {
        if model.efforts.contains(&e) {
            e.to_string()
        } else if e == "max" && model.efforts.contains(&"high") {
            "high".to_string()
        } else {
            model.efforts.last().copied().unwrap_or(e).to_string()
        }
    });
    (id, eff)
}
