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
        // Unknown custom routes have no verified effort variants.
        let efforts = Vec::new();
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
    for model in &mut out {
        if model.id.is_empty() || model.id.contains('#') {
            model.efforts.clear();
        }
        model.efforts.retain(|level| match level.as_str() {
            "low" | "medium" | "high" | "xhigh" | "max" => true,
            "ultra" => model.kind == AgentKind::CodexCli,
            _ => false,
        });
    }
    out
}

/// Resuelve el par `(model_id, effort)` exacto que espera cada CLI para un `ActiveModel`.
pub fn resolve_active_model(
    model: &ActiveModel,
    effort: Option<&'static str>,
) -> (Option<String>, Option<String>) {
    let id = (!model.id.is_empty()).then(|| model.id.clone());
    if model.kind == AgentKind::Antigravity && !model.id.is_empty() {
        if model.id.to_ascii_lowercase().contains("orchestrator") || model.efforts.is_empty() {
            return (id, None);
        }
        // AGY lists concrete model-level pairs. Auto selects an available default.
        let suffix = effort.or_else(|| model.efforts.iter().find(|s| *s == "medium").map(String::as_str))
            .or_else(|| model.efforts.first().map(String::as_str));
        return (suffix.map(|e| format!("{}-{e}",model.id)), None);
    }
    // A manual selection is never remapped to a lower level. Dispatch validates
    // the supported list before starting a turn.
    (id, effort.map(str::to_owned))
}

#[allow(dead_code)]
pub fn resolve_model_and_effort(
    model: &ModelChoice,
    effort: Option<&'static str>,
) -> (Option<String>, Option<String>) {
    resolve_active_model(&static_choice_to_active(model), effort)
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

#[cfg(test)]
#[test]
fn every_selectable_effort_matches_launch_arguments() {
    use orchestrator_core::AgentLaunchSpec;
    let discovered = if let Ok(file) = std::env::var("COCKPIT_TEST_CATALOG") {
        let cache: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let mut models: Vec<DiscoveredModel> = serde_json::from_value(cache["models"].clone()).unwrap();
        for model in &mut models {
            if model.source == "opencode-cli" { model.efforts.clear(); }
        }
        models
    } else { Vec::new() };
    let models = all_models_with_discovered(&[], &discovered);
    let mut pairs = 0;
    let mut routes = 0;
    for model in &models {
        if model.id.is_empty() { continue }
        routes += 1;
        for level in ["low","medium","high","xhigh","max","ultra"].into_iter()
            .filter(|key| model.efforts.iter().any(|e| e == key))
        {
            let (id, effort) = resolve_active_model(model, Some(level));
            if model.kind == AgentKind::Antigravity {
                assert_eq!(id,Some(format!("{}-{level}",model.id)));
                assert_eq!(effort,None);
            } else {
                assert_eq!(effort.as_deref(), Some(level));
                assert_eq!(id.as_deref(),Some(model.id.as_str()));
            }
            pairs += 1;
            if std::env::var_os("COCKPIT_TEST_CATALOG").is_none() { continue; }
            for resume in [None,Some("local-fixture".to_owned())] {
                let mut spec = AgentLaunchSpec::new(model.kind, "local check", std::env::temp_dir());
                spec.permission_profile = orchestrator_core::PermissionProfile::FullAutoBypass;
                spec.model = id.clone();
                spec.effort = effort.clone();
                spec.resume_id = resume;
                spec.pc_control = true;
                spec.lean_mcp = true;
                spec.env.push(("COCKPIT_THREAD_ID".into(),"local-fixture".into()));
                let (_, args, _) = orchestrator_runtime::agent_runner::build_headless_invocation(&spec).unwrap();
                let value = |flag: &str| args.windows(2).find(|p| p[0]==flag).map(|p|p[1].as_str());
                match model.kind {
                    AgentKind::CodexCli => assert!(args.contains(&format!("model_reasoning_effort=\"{level}\""))),
                    AgentKind::ClaudeCode => assert_eq!(value("--effort"),Some(level)),
                    AgentKind::Antigravity => assert_eq!(value("--model"),id.as_deref()),
                    AgentKind::OpenCode => assert_eq!(value("-m"),Some(format!("{}#{level}",model.id).as_str())),
                }
                assert!(args.iter().any(|v|v.contains("pc_screenshot") && v.contains("pc_launch_app") && v.contains("fs_read_range")));
            }
        }
    }
    println!("effort matrix: {routes} model routes, {pairs} selectable levels, {} discovered",discovered.len());
    assert!(pairs > 0);
}
