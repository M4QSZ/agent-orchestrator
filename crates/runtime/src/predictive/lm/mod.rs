//! Motor estadístico bilingüe (ES/EN) sin IA: Kneser-Ney (1..4 gramas) + caché de conversación.

pub mod backfill;
pub mod cache;
pub mod decode;
pub mod ingest;
pub mod kneser_ney;
pub mod langid;
pub mod mixer;
pub mod persist;
pub mod project_store;
pub mod store;
pub mod triggers;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::{Arc, RwLock};

pub use backfill::backfill_from_workspace_in;
pub use cache::SessionCache;
pub use decode::{LmPrediction, decode_draft, decode_draft_in_project, prob_to_pipeline_score};
pub use ingest::ingest_user_text;
pub use langid::{Lang, detect_sentence_lang};
pub use persist::{load_store_in, migrate_from_usage, save_store_in};
pub use project_store::ProjectLmBank;
pub use store::NgramStore;
pub use triggers::TriggerIndex;

use crate::autocomplete_usage::{AutocompleteUsage, now_unix_secs};
use crate::skills::app_data_dir;

/// Par de modelos de lenguaje personales separados por idioma (español e inglés)
/// más un banco liviano de mini-stores aislados por proyecto activo.
#[derive(Debug, Clone, Default)]
pub struct BilingualLm {
    pub es: NgramStore,
    pub en: NgramStore,
    pub projects: ProjectLmBank,
}

impl BilingualLm {
    pub fn load() -> Self {
        Self::load_in(&app_data_dir())
    }

    pub fn load_in(base_dir: &Path) -> Self {
        let es = load_store_in(base_dir, Lang::Es).unwrap_or_default();
        let en = load_store_in(base_dir, Lang::En).unwrap_or_default();
        Self {
            es,
            en,
            projects: ProjectLmBank::default(),
        }
    }

    pub fn save_in(&self, base_dir: &Path) {
        let _ = save_store_in(&self.es, base_dir, Lang::Es);
        let _ = save_store_in(&self.en, base_dir, Lang::En);
    }

    pub fn save_async(&self) {
        let cloned = self.clone();
        std::thread::spawn(move || {
            cloned.save_in(&app_data_dir());
        });
    }

    pub fn observe_user_prompt(&mut self, text: &str, default_es: bool, now_secs: u64) -> usize {
        ingest_user_text(&mut self.es, &mut self.en, text, default_es, 1, now_secs)
    }

    pub fn observe_user_prompt_in_project(
        &mut self,
        text: &str,
        project_dir: &str,
        default_es: bool,
        now_secs: u64,
    ) -> usize {
        let n = self.observe_user_prompt(text, default_es, now_secs);
        if !project_dir.trim().is_empty() {
            self.projects
                .observe_prompt(project_dir, text, default_es, 1, now_secs);
        }
        n
    }

    pub fn seed_project_stores(
        &mut self,
        phrases: &std::collections::HashMap<String, crate::autocomplete_usage::PhraseEntry>,
        default_es: bool,
    ) {
        self.projects.seed_from_phrases(phrases, default_es);
    }

    pub fn observe_user_prompt_now(&mut self, text: &str, default_es: bool) -> usize {
        self.observe_user_prompt(text, default_es, now_unix_secs())
    }

    pub fn migrate_from_usage_if_empty(&mut self, usage: &AutocompleteUsage, default_es: bool) -> usize {
        if self.es.total_tokens > 0 || self.en.total_tokens > 0 {
            return 0;
        }
        migrate_from_usage(&mut self.es, &mut self.en, usage, default_es)
    }

    pub fn needs_backfill(&self) -> bool {
        !(self.es.backfilled && self.en.backfilled)
    }

    pub fn total_tokens_for(&self, prefer_spanish: bool) -> u64 {
        if prefer_spanish {
            self.es.total_tokens
        } else {
            self.en.total_tokens
        }
    }

    pub fn is_known_personal_word(&self, folded: &str) -> bool {
        self.es.is_known_word(folded) || self.en.is_known_word(folded)
    }

    pub fn top_personal_words(&self, prefer_spanish: bool, limit: usize) -> Vec<String> {
        let primary = if prefer_spanish { &self.es } else { &self.en };
        let secondary = if prefer_spanish { &self.en } else { &self.es };
        let mut out = primary.top_personal_words(limit);
        if out.len() < limit {
            let rem = limit - out.len();
            out.extend(secondary.top_personal_words(rem));
        }
        out
    }

    pub fn predict(
        &self,
        current_line: &str,
        cache: Option<&SessionCache>,
        default_prefer_spanish: bool,
    ) -> Option<LmPrediction> {
        self.predict_in_project(current_line, "", cache, default_prefer_spanish)
    }

    pub fn predict_in_project(
        &self,
        current_line: &str,
        project_dir: &str,
        cache: Option<&SessionCache>,
        default_prefer_spanish: bool,
    ) -> Option<LmPrediction> {
        let lang = detect_sentence_lang(current_line.trim_start(), default_prefer_spanish);
        let project_store = self.projects.store_for(project_dir, lang);
        decode_draft_in_project(
            &self.es,
            &self.en,
            project_store,
            cache,
            current_line,
            default_prefer_spanish,
        )
    }

    /// Lanza en segundo plano el backfill único desde `workspace_state` + guardado atómico.
    pub fn spawn_background_backfill(shared: Arc<RwLock<BilingualLm>>, default_es: bool) {
        let needs = shared.read().ok().is_some_and(|g| g.needs_backfill());
        if !needs {
            return;
        }
        std::thread::spawn(move || {
            let dir = app_data_dir();
            let mut local = BilingualLm::load_in(&dir);
            let added = backfill_from_workspace_in(&mut local.es, &mut local.en, &dir, default_es);
            local.save_in(&dir);
            if added > 0
                && let Ok(mut guard) = shared.write()
            {
                if guard.es.total_tokens < local.es.total_tokens {
                    guard.es = local.es;
                } else {
                    guard.es.backfilled = true;
                }
                if guard.en.total_tokens < local.en.total_tokens {
                    guard.en = local.en;
                } else {
                    guard.en.backfilled = true;
                }
            }
        });
    }
}
