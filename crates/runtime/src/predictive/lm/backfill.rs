//! Backfill histórico único desde `workspace_state` de Cockpit hacia `BilingualLm`.

use std::path::Path;

use super::ingest::ingest_user_text;
use super::store::NgramStore;
use crate::autocomplete_usage::now_unix_secs;
use crate::workspace_state::load_workspace_state_in;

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
    if let Some(state) = load_workspace_state_in(base_dir) {
        for thread in &state.threads {
            if thread.trashed_at.is_some() {
                continue;
            }
            for turn in &thread.turns {
                if !turn.is_user {
                    continue;
                }
                let text = turn.user_text.trim();
                if text.is_empty() {
                    continue;
                }
                tokens_added += ingest_user_text(store_es, store_en, text, default_es, 1, now);
            }
        }
    }
    store_es.backfilled = true;
    store_en.backfilled = true;
    tokens_added
}
