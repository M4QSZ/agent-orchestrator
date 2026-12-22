//! Tipos y persistencia en disco de modelos personalizados (`custom-models.json`) y descubiertos.

use std::path::PathBuf;

use orchestrator_core::AgentKind;
use serde::{Deserialize, Serialize};

use super::parse_opencode::{model_is_free, opencode_model_hint};
use crate::skills::app_data_dir;

/// Modelo personalizado registrado por el usuario o por una herramienta MCP.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomModel {
    pub id: String,
    pub label: String,
    pub kind: AgentKind,
    #[serde(default)]
    pub hint: String,
}

/// Modelo detectado dinámicamente en uno de los CLIs o cachés locales.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredModel {
    pub id: String,
    pub label: String,
    pub kind: AgentKind,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub efforts: Vec<String>,
    #[serde(default)]
    pub context_window: Option<u64>,
    #[serde(default)]
    pub is_free: bool,
    #[serde(default)]
    pub source: String,
}

/// Caché en disco de modelos descubiertos junto con la marca de sincronización UTC.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiscoveredModelsCache {
    #[serde(default)]
    pub synced_at_utc: i64,
    #[serde(default)]
    pub models: Vec<DiscoveredModel>,
}

fn path() -> PathBuf {
    app_data_dir().join("custom-models.json")
}

/// Devuelve `true` cuando `discovered` contiene una instantánea autoritativa en vivo
/// del catálogo del motor `kind` (de modo que debe sustituir al catálogo estático de respaldo).
pub fn has_authoritative_discovery(kind: AgentKind, discovered: &[DiscoveredModel]) -> bool {
    discovered.iter().any(|dm| {
        dm.kind == kind
            && match kind {
                AgentKind::Antigravity => dm.source == "agy-cli",
                AgentKind::CodexCli => dm.source == "codex-cache",
                AgentKind::ClaudeCode => dm.source == "claude-catalog",
                AgentKind::OpenCode => matches!(dm.source.as_str(),"opencode-cli" | "opencode-variants"),
            }
    })
}

/// Convierte un [`DiscoveredModel`] al identificador concreto que espera su CLI
/// (en Antigravity añade `-<effort>` cuando el modelo expone niveles de esfuerzo).
pub fn concrete_cli_model_id(dm: &DiscoveredModel, preferred_effort: Option<&str>) -> String {
    if dm.kind == AgentKind::Antigravity
        && !dm.efforts.is_empty()
        && !dm.id.to_ascii_lowercase().contains("orchestrator")
    {
        let suffix = preferred_effort
            .filter(|pref| dm.efforts.iter().any(|e| e.eq_ignore_ascii_case(pref)))
            .or_else(|| dm.efforts.iter().find(|e| *e == "medium").map(String::as_str))
            .or_else(|| dm.efforts.first().map(String::as_str))
            .unwrap_or("medium");
        return format!("{}-{suffix}", dm.id);
    }
    dm.id.clone()
}

/// Elige un modelo concreto y disponible en vivo para `kind` a partir de `discovered`.
/// Cuando `prefer_fast` es `true`, prioriza rutas ligeras/rápidas o `$0`.
pub fn resolve_live_engine_model(
    kind: AgentKind,
    discovered: &[DiscoveredModel],
    prefer_fast: bool,
) -> Option<String> {
    let pool: Vec<&DiscoveredModel> = discovered
        .iter()
        .filter(|dm| {
            dm.kind == kind
                && !dm.id.trim().is_empty()
                && !dm.id.starts_with("opencode-go/")
                && !dm.id.eq_ignore_ascii_case("groq/qwen/qwen3.8-27b")
        })
        .collect();
    if pool.is_empty() {
        return None;
    }

    let find_needle = |needle: &str| -> Option<&DiscoveredModel> {
        pool.iter()
            .copied()
            .find(|dm| dm.id.to_ascii_lowercase().contains(needle))
    };

    let chosen = match kind {
        AgentKind::Antigravity => {
            let needles: &[&str] = if prefer_fast {
                &["flash", "hydrogen", "neon", "carbon"]
            } else {
                &["neon", "carbon", "hydrogen", "flash"]
            };
            needles
                .iter()
                .find_map(|n| find_needle(n))
                .or_else(|| {
                    pool.iter()
                        .copied()
                        .find(|dm| !dm.id.to_ascii_lowercase().contains("orchestrator"))
                })
                .or_else(|| pool.first().copied())
        }
        AgentKind::CodexCli => {
            let needles: &[&str] = if prefer_fast {
                &["luna", "mini", "nano", "sol"]
            } else {
                &["sol", "astra", "terra", "luna"]
            };
            needles
                .iter()
                .find_map(|n| find_needle(n))
                .or_else(|| pool.first().copied())
        }
        AgentKind::ClaudeCode => {
            let needles: &[&str] = if prefer_fast {
                &["haiku", "sonnet", "opus"]
            } else {
                &["sonnet", "opus", "haiku"]
            };
            needles
                .iter()
                .find_map(|n| {
                    pool.iter().copied().find(|dm| {
                        dm.source == "claude-catalog" && dm.id.to_ascii_lowercase().contains(n)
                    })
                })
                .or_else(|| needles.iter().find_map(|n| find_needle(n)))
                .or_else(|| pool.first().copied())
        }
        AgentKind::OpenCode => {
            let zen_free: Vec<&DiscoveredModel> = pool
                .iter()
                .copied()
                .filter(|dm| dm.is_free && dm.id.starts_with("opencode/"))
                .collect();
            let preferred_zen = ["deepseek", "flash", "big-pickle", "lightning"]
                .iter()
                .find_map(|n| {
                    zen_free
                        .iter()
                        .copied()
                        .find(|dm| dm.id.to_ascii_lowercase().contains(n))
                })
                .or_else(|| zen_free.first().copied());
            preferred_zen
                .or_else(|| pool.iter().copied().find(|dm| dm.is_free))
                .or_else(|| pool.first().copied())
        }
    }?;

    Some(concrete_cli_model_id(chosen, Some("medium")))
}

/// Ruta al archivo `discovered-models.json`.
pub fn discovered_path() -> PathBuf {
    app_data_dir().join("discovered-models.json")
}

pub(super) fn retired_opencode_route(kind: AgentKind, id: &str) -> bool {
    kind == AgentKind::OpenCode
        && id
            .split_once('/')
            .is_some_and(|(provider, _)| provider.eq_ignore_ascii_case("github-models"))
}

/// Carga la lista de modelos personalizados filtrando rutas retiradas.
pub fn load_custom_models() -> Vec<CustomModel> {
    let Ok(raw) = std::fs::read_to_string(path()) else {
        return Vec::new();
    };
    let mut models: Vec<CustomModel> = serde_json::from_str(&raw).unwrap_or_default();
    models.retain(|model| !retired_opencode_route(model.kind, &model.id));
    models
}

/// Guarda la lista completa de modelos personalizados en `custom-models.json`.
pub fn save_custom_models(list: &[CustomModel]) -> Result<(), String> {
    let dir = app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    std::fs::write(path(), json).map_err(|e| e.to_string())
}

/// Inserta o actualiza un modelo personalizado.
pub fn upsert_custom_model(model: CustomModel) -> Result<(), String> {
    if retired_opencode_route(model.kind, &model.id) {
        return Err("El proveedor GitHub Models fue retirado.".into());
    }
    let mut list = load_custom_models();
    if let Some(existing) = list
        .iter_mut()
        .find(|m| m.kind == model.kind && m.id == model.id)
    {
        *existing = model;
    } else {
        list.push(model);
    }
    save_custom_models(&list)
}

/// Elimina un modelo personalizado por motor e identificador.
pub fn remove_custom_model(kind: AgentKind, id: &str) -> Result<bool, String> {
    let mut list = load_custom_models();
    let before = list.len();
    list.retain(|m| !(m.kind == kind && m.id == id));
    if list.len() == before {
        return Ok(false);
    }
    save_custom_models(&list)?;
    Ok(true)
}

/// Carga el caché de modelos descubiertos aplicando clasificación de gratuidad actualizada.
pub fn load_discovered_cache() -> DiscoveredModelsCache {
    let Ok(raw) = std::fs::read_to_string(discovered_path()) else {
        return DiscoveredModelsCache::default();
    };
    let mut cache: DiscoveredModelsCache = serde_json::from_str(&raw).unwrap_or_default();
    cache
        .models
        .retain(|model| !retired_opencode_route(model.kind, &model.id));
    for model in &mut cache.models {
        if model.kind == AgentKind::OpenCode
            && let Some((provider, _)) = model.id.split_once('/')
        {
            // Older caches assigned low/medium/high to every route unconditionally.
            if model.source == "opencode-cli" { model.efforts.clear(); }
            model.is_free = model_is_free(provider, &model.id);
            model.hint = opencode_model_hint(provider, &model.id, model.is_free);
        } else if model.kind == AgentKind::Antigravity
            && model.id.to_ascii_lowercase().contains("orchestrator")
        {
            model.efforts.clear();
        }
    }
    cache
}

/// Devuelve solo el vector de modelos del caché persistido.
pub fn load_discovered_models() -> Vec<DiscoveredModel> {
    load_discovered_cache().models
}

/// Guarda de forma atómica el caché `discovered-models.json`.
pub fn save_discovered_cache(cache: &DiscoveredModelsCache) -> Result<(), String> {
    let dir = app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = discovered_path();
    let tmp = p.with_extension("tmp");
    let json = serde_json::to_vec_pretty(cache).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    if p.exists() {
        let _ = std::fs::remove_file(&p);
    }
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

pub(super) fn prettify_model_slug(raw: &str) -> String {
    let leaf = raw.rsplit('/').next().unwrap_or(raw);
    let leaf = leaf.strip_suffix(":free").unwrap_or(leaf);
    // Versiones partidas por guiones (`claude-opus-5-6`) se muestran con punto (`5.6`).
    let is_ver = |s: &str| (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts: Vec<String> = Vec::new();
    let mut prev_ver = false;
    for seg in leaf.split('-').filter(|s| !s.is_empty()) {
        match parts.last_mut() {
            Some(last) if prev_ver && is_ver(seg) => {
                last.push('.');
                last.push_str(seg);
            }
            _ => parts.push(seg.to_string()),
        }
        prev_ver = is_ver(seg);
    }
    let words: Vec<String> = parts
        .iter()
        .map(|w| {
            let lower = w.to_ascii_lowercase();
            match lower.as_str() {
                "gpt" => "GPT".to_string(),
                "glm" => "GLM".to_string(),
                "hy4" => "HY4".to_string(),
                "oss" => "OSS".to_string(),
                "vl" => "VL".to_string(),
                "it" => "IT".to_string(),
                "free" => "Free".to_string(),
                "deepseek" => "DeepSeek".to_string(),
                "nemotron" => "Nemotron".to_string(),
                "gemini" => "Gemini".to_string(),
                "claude" => "Claude".to_string(),
                "qwen" => "Qwen".to_string(),
                "kimi" => "Kimi".to_string(),
                "grok" => "Grok".to_string(),
                _ => {
                    let mut chars = w.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                        None => String::new(),
                    }
                }
            }
        })
        .collect();
    if words.is_empty() {
        raw.to_string()
    } else {
        words.join(" ")
    }
}
