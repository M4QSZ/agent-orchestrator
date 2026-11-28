//! Detector de deriva arquitectónica (`.cockpit/arch.json`, 0 tokens LLM).
//! Valida fronteras entre capas tras aplicar parches para evitar dependencias prohibidas.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::glob::glob_matches;

/// Regla individual de frontera arquitectónica.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchRule {
    /// Glob de archivos afectados (ej. `"crates/core/**/*.rs"`).
    pub source_glob: String,
    /// Patrón de código o import prohibido (ej. `"orchestrator_runtime"`).
    pub forbid_pattern: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Configuración de `.cockpit/arch.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArchConfig {
    #[serde(default)]
    pub rules: Vec<ArchRule>,
}

/// Carga `.cockpit/arch.json` desde `project_root` o devuelve configuración vacía.
pub fn load_arch_config(project_root: &Path) -> ArchConfig {
    let path = project_root.join(".cockpit").join("arch.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Comprueba si `content` en `file_path` infringe alguna regla de `.cockpit/arch.json`.
pub fn check_architecture_drift(
    project_root: &Path,
    file_path: &Path,
    content: &str,
) -> Option<String> {
    let cfg = load_arch_config(project_root);
    if cfg.rules.is_empty() {
        return None;
    }
    let rel = file_path
        .strip_prefix(project_root)
        .unwrap_or(file_path)
        .to_string_lossy()
        .replace('\\', "/");
    for rule in cfg.rules {
        if rule.forbid_pattern.trim().is_empty() {
            continue;
        }
        if glob_matches(&rule.source_glob, &rel) && content.contains(&rule.forbid_pattern) {
            let why = rule
                .reason
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("violación de frontera en `.cockpit/arch.json`");
            return Some(format!(
                "[ArchDrift] `{rel}` contiene `{}` prohibido ({why}).",
                rule.forbid_pattern
            ));
        }
    }
    None
}
