//! Mini-almacenes `NgramStore` por proyecto (`$0`, `<1 ms` en carga, 0 archivos extra en disco).
//!
//! Separa el vocabulario y colocaciones de cada repositorio (`agent-orchestrator` vs `inertia` vs otros)
//! para interpolar `P_project` con el LM global y la caché del hilo activo sin contaminación cruzada.

use std::collections::HashMap;

use super::ingest::ingest_user_text;
use super::langid::Lang;
use super::store::NgramStore;
use crate::autocomplete_usage::PhraseEntry;

const MAX_PROJECT_STORES: usize = 12;

#[derive(Debug, Clone, Default)]
pub struct ProjectLangPair {
    pub es: NgramStore,
    pub en: NgramStore,
    pub last_used_secs: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ProjectLmBank {
    projects: HashMap<String, ProjectLangPair>,
}

pub fn normalize_project_key(project_dir: &str) -> String {
    project_dir
        .trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

impl ProjectLmBank {
    pub fn observe_prompt(
        &mut self,
        project_dir: &str,
        raw_text: &str,
        default_es: bool,
        weight: u32,
        now_secs: u64,
    ) -> usize {
        let key = normalize_project_key(project_dir);
        if key.is_empty() {
            return 0;
        }
        let pair = self.projects.entry(key).or_default();
        pair.last_used_secs = pair.last_used_secs.max(now_secs);
        let added = ingest_user_text(&mut pair.es, &mut pair.en, raw_text, default_es, weight, now_secs);
        if self.projects.len() > MAX_PROJECT_STORES {
            self.evict_oldest();
        }
        added
    }

    /// Reconstruye los mini-stores por proyecto desde `AutocompleteUsage::phrases` ya cargadas en memoria.
    pub fn seed_from_phrases(&mut self, phrases: &HashMap<String, PhraseEntry>, default_es: bool) {
        for entry in phrases.values() {
            if entry.project_dir.trim().is_empty() || entry.dismiss_count >= 3 {
                continue;
            }
            let weight = entry.count.clamp(1, 6);
            self.observe_prompt(
                &entry.project_dir,
                &entry.text,
                default_es,
                weight,
                entry.last_used_secs,
            );
        }
    }

    pub fn store_for(&self, project_dir: &str, lang: Lang) -> Option<&NgramStore> {
        let key = normalize_project_key(project_dir);
        if key.is_empty() {
            return None;
        }
        let pair = self.projects.get(&key)?;
        let store = match lang {
            Lang::Es => &pair.es,
            Lang::En => &pair.en,
        };
        (store.total_tokens >= 4).then_some(store)
    }

    fn evict_oldest(&mut self) {
        if let Some(oldest_key) = self
            .projects
            .iter()
            .min_by_key(|(_, v)| v.last_used_secs)
            .map(|(k, _)| k.clone())
        {
            self.projects.remove(&oldest_key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolates_vocabulary_between_projects() {
        let mut bank = ProjectLmBank::default();
        let now = 1_750_000_000;
        for _ in 0..3 {
            bank.observe_prompt("C:/dev/inertia", "compila el shader de escultura", true, 1, now);
            bank.observe_prompt("C:/dev/cockpit", "compila el binario de gpui", true, 1, now);
        }
        let inertia = bank.store_for("C:\\dev\\inertia\\", Lang::Es).expect("inertia store");
        let cockpit = bank.store_for("C:/dev/cockpit", Lang::Es).expect("cockpit store");
        assert!(inertia.is_known_word("shader"));
        assert!(!inertia.is_known_word("gpui"));
        assert!(cockpit.is_known_word("gpui"));
        assert!(!cockpit.is_known_word("shader"));
    }
}
