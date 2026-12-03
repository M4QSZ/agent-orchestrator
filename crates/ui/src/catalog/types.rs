//! Tipos base del catálogo y resolución de modelos activos + niveles de esfuerzo por motor.

use orchestrator_core::AgentKind;
use orchestrator_runtime::models::{CustomModel, DiscoveredModel, has_authoritative_discovery};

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

fn static_choice_to_active(m: &ModelChoice) -> ActiveModel {
    ActiveModel {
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
    }
}

fn is_generic_discovered_hint(hint: &str) -> bool {
    let trimmed = hint.trim();
    trimmed.is_empty()
        || trimmed == "Cuenta Antigravity (Live)"
        || trimmed == "Detectado live"
        || trimmed.starts_with("Claude Code (Live)")
}

/// Construye la lista activa por motor: cuando existe descubrimiento live autoritativo para un
/// motor (`agy-cli`, `codex-cache`, `claude-catalog`, `opencode-cli`), reemplaza el respaldo
/// estático para reflejar altas y bajas reales sin actualizar Cockpit; conserva siempre el selector
/// Auto por motor y los modelos personalizados.
pub fn all_models_with_discovered(
    custom: &[CustomModel],
    discovered: &[DiscoveredModel],
) -> Vec<ActiveModel> {
    let mut out: Vec<ActiveModel> = Vec::new();
    let push_discovered = |out: &mut Vec<ActiveModel>, dm: &DiscoveredModel| {
        if out
            .iter()
            .any(|existing| existing.kind == dm.kind && existing.id.eq_ignore_ascii_case(&dm.id))
        {
            return;
        }
        let static_match = MODELS
            .iter()
            .find(|m| m.kind == dm.kind && !m.id.is_empty() && m.id.eq_ignore_ascii_case(&dm.id));
        let hint = if is_generic_discovered_hint(&dm.hint) {
            static_match
                .map(|m| m.hint.to_string())
                .unwrap_or_else(|| {
                    if dm.hint.is_empty() {
                        "Detectado live".into()
                    } else {
                        dm.hint.clone()
                    }
                })
        } else {
            dm.hint.clone()
        };
        out.push(ActiveModel {
            kind: dm.kind,
            id: dm.id.clone(),
            label: dm.label.clone(),
            hint,
            efforts: dm.efforts.clone(),
            is_custom: false,
            is_discovered: true,
            is_free_hint: dm.is_free,
            context_window: dm.context_window,
        });
    };

    for kind in [
        AgentKind::ClaudeCode,
        AgentKind::CodexCli,
        AgentKind::Antigravity,
        AgentKind::OpenCode,
    ] {
        if has_authoritative_discovery(kind, discovered) {
            for dm in discovered.iter().filter(|dm| dm.kind == kind) {
                push_discovered(&mut out, dm);
            }
            if let Some(auto_entry) = MODELS.iter().find(|m| m.kind == kind && m.id.is_empty()) {
                out.push(static_choice_to_active(auto_entry));
            }
        } else {
            for m in MODELS.iter().filter(|m| m.kind == kind && !m.id.is_empty()) {
                out.push(static_choice_to_active(m));
            }
            for dm in discovered.iter().filter(|dm| dm.kind == kind) {
                push_discovered(&mut out, dm);
            }
            if let Some(auto_entry) = MODELS.iter().find(|m| m.kind == kind && m.id.is_empty()) {
                out.push(static_choice_to_active(auto_entry));
            }
        }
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
            Some("xhigh") => 3,
            Some("max") => 4,
            Some("ultra") => 5,
            _ => 3,
        };
        let ordered = ["low", "medium", "high", "xhigh", "max", "ultra"];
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
            Some("xhigh") => 3,
            Some("max") => 4,
            Some("ultra") => 5,
            _ => 3,
        };
        let ordered = ["low", "medium", "high", "xhigh", "max", "ultra"];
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

#[cfg(test)]
mod tests {
    use super::*;

    fn dm(kind: AgentKind, id: &str, label: &str, efforts: &[&str], source: &str) -> DiscoveredModel {
        DiscoveredModel {
            id: id.into(),
            label: label.into(),
            kind,
            hint: String::new(),
            efforts: efforts.iter().map(|s| (*s).to_string()).collect(),
            context_window: Some(1_000_000),
            is_free: id.ends_with("-free"),
            source: source.into(),
        }
    }

    #[test]
    fn authoritative_discovery_replaces_retired_static_models_per_engine() {
        let discovered = vec![
            dm(AgentKind::Antigravity, "gemini-4-neon", "Gemini 4 Neon", &["low", "medium", "high", "xhigh"], "agy-cli"),
            dm(AgentKind::Antigravity, "gemini-4-carbon", "Gemini 4 Carbon", &["low", "medium", "high"], "agy-cli"),
            dm(AgentKind::CodexCli, "gpt-6.2-sol", "GPT-6.2 Sol", &["low", "medium", "high", "ultra"], "codex-cache"),
            dm(AgentKind::ClaudeCode, "claude-opus-5-5", "Opus 5.5", &["low", "medium", "high", "xhigh", "max"], "claude-catalog"),
            dm(AgentKind::OpenCode, "opencode/seaglass-alpha-free", "Seaglass Alpha Free", &["low", "medium", "high"], "opencode-cli"),
        ];
        let custom = vec![CustomModel {
            id: "my/custom-model".into(),
            label: "My Custom".into(),
            kind: AgentKind::OpenCode,
            hint: "Local".into(),
        }];
        let list = all_models_with_discovered(&custom, &discovered);

        // Retired static models are automatically pruned once authoritative live discovery exists.
        assert!(!list.iter().any(|m| m.kind == AgentKind::Antigravity && m.id == "gemini-3.8-flash"));
        assert!(!list.iter().any(|m| m.kind == AgentKind::Antigravity && m.id == "gemini-4-argon"));
        assert!(!list.iter().any(|m| m.kind == AgentKind::Antigravity && m.id == "gpt-oss-120b"));
        assert!(!list.iter().any(|m| m.kind == AgentKind::CodexCli && m.id == "gpt-reserve"));
        assert!(!list.iter().any(|m| m.kind == AgentKind::ClaudeCode && m.id == "claude-opus-4-8"));
        assert!(!list.iter().any(|m| m.kind == AgentKind::OpenCode && m.id == "opencode/longcat-2.5-free"));

        // Live models, live efforts, Auto selectors, and user custom models are preserved.
        assert!(list.iter().any(|m| m.kind == AgentKind::Antigravity && m.id == "gemini-4-carbon"));
        assert!(list.iter().any(|m| m.kind == AgentKind::CodexCli && m.id == "gpt-6.2-sol" && m.efforts.contains(&"ultra".to_string())));
        assert!(list.iter().any(|m| m.kind == AgentKind::ClaudeCode && m.id == "claude-opus-5-5" && m.efforts.contains(&"xhigh".to_string())));
        assert!(list.iter().any(|m| m.kind == AgentKind::OpenCode && m.id == "opencode/seaglass-alpha-free"));
        assert!(list.iter().any(|m| m.kind == AgentKind::OpenCode && m.id == "my/custom-model" && m.is_custom));
        for kind in [AgentKind::ClaudeCode, AgentKind::CodexCli, AgentKind::Antigravity, AgentKind::OpenCode] {
            assert!(list.iter().any(|m| m.kind == kind && m.id.is_empty()), "missing Auto entry for {kind:?}");
        }
    }

    #[test]
    fn non_authoritative_discovery_keeps_static_fallback_models() {
        let alias_only = vec![dm(AgentKind::ClaudeCode, "opus", "Claude Opus", &["high"], "claude-alias")];
        let list = all_models_with_discovered(&[], &alias_only);
        assert!(list.iter().any(|m| m.kind == AgentKind::ClaudeCode && m.id == "claude-opus-5-5"));
        assert!(list.iter().any(|m| m.kind == AgentKind::ClaudeCode && m.id == "opus"));
        assert!(list.iter().any(|m| m.kind == AgentKind::Antigravity && m.id == "gemini-4-neon"));
    }
}
