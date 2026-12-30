//! Backfill histórico único desde `workspace_state` de Cockpit hacia `BilingualLm`.

use std::path::Path;
use std::sync::OnceLock;

use serde::Deserialize;

use super::ingest::ingest_user_text;
use super::store::NgramStore;
use crate::autocomplete_usage::now_unix_secs;

type WorkspacePromptLoader = fn(&Path) -> Vec<String>;
static WORKSPACE_PROMPT_LOADER: OnceLock<WorkspacePromptLoader> = OnceLock::new();

/// Registra el cargador completo de prompts históricos (SQLite + split sessions) desde `orchestrator-runtime`.
pub fn register_workspace_prompt_loader(loader: WorkspacePromptLoader) {
    let _ = WORKSPACE_PROMPT_LOADER.set(loader);
}

#[derive(Deserialize)]
struct WorkspaceStateLite {
    #[serde(default)]
    threads: Vec<ThreadLite>,
}

#[derive(Deserialize)]
struct ThreadLite {
    #[serde(default)]
    trashed_at: Option<serde_json::Value>,
    #[serde(default)]
    turns: Vec<TurnLite>,
}

#[derive(Deserialize)]
struct TurnLite {
    #[serde(default)]
    is_user: bool,
    #[serde(default)]
    user_text: String,
}

fn fallback_load_prompts_in(base_dir: &Path) -> Vec<String> {
    let mut prompts = Vec::new();
    for file in ["workspace_index.json", "workspace_state.json"] {
        let path = base_dir.join(file);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(state) = serde_json::from_str::<WorkspaceStateLite>(&raw) else {
            continue;
        };
        for thread in state.threads {
            if thread.trashed_at.is_some() {
                continue;
            }
            for turn in thread.turns {
                if !turn.is_user {
                    continue;
                }
                let text = turn.user_text.trim();
                if !text.is_empty() {
                    prompts.push(text.to_string());
                }
            }
        }
        if !prompts.is_empty() {
            break;
        }
    }
    prompts
}

/// Recorre hilos históricos no eliminados en `base_dir` e ingiere los prompts del usuario
/// por idioma (ES/EN). Solo corre una vez (`backfilled == false`).
pub fn backfill_from_workspace_in(
    store_es: &mut NgramStore,
    store_en: &mut NgramStore,
    base_dir: &Path,
    default_es: bool,
) -> usize {
    if store_es.backfilled && store_en.backfilled {
        return 0;
    }
    let now = now_unix_secs();
    let mut tokens_added = 0usize;
    let prompts = match WORKSPACE_PROMPT_LOADER.get() {
        Some(loader) => loader(base_dir),
        None => fallback_load_prompts_in(base_dir),
    };
    for text in prompts {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        tokens_added += ingest_user_text(store_es, store_en, trimmed, default_es, 1, now);
    }
    store_es.backfilled = true;
    store_en.backfilled = true;
    tokens_added
}
