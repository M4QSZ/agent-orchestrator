//! Persistencia y ranking por frecuencia + recencia (*frecency*) para autocompletado
//! de `/comandos`, `@archivos` y sugerencias *ghost-text* en el composer de Cockpit.
//!
//! Se guarda de forma atómica en `<app_data_dir>/autocomplete_usage.json` para que tus
//! comandos, archivos y frases más usadas suban siempre al #1 y nunca desaparezcan
//! aunque un chat crezca más allá de los últimos turnos.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const MAX_SLASH_ENTRIES: usize = 160;
const MAX_FILE_ENTRIES: usize = 300;
const MAX_PHRASE_ENTRIES: usize = 240;
const MIN_PHRASE_CHARS: usize = 8;
const MAX_PHRASE_CHARS: usize = 160;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsageEntry {
    pub count: u32,
    pub last_used_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhraseEntry {
    pub text: String,
    pub count: u32,
    pub last_used_secs: u64,
    #[serde(default)]
    pub project_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutocompleteUsage {
    #[serde(default)]
    pub slash: HashMap<String, UsageEntry>,
    #[serde(default)]
    pub files: HashMap<String, UsageEntry>,
    #[serde(default)]
    pub phrases: HashMap<String, PhraseEntry>,
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Normaliza a minúsculas sin tildes españolas para coincidencia tolerante de prefijos.
pub fn fold_spanish(s: &str) -> String {
    s.chars()
        .map(|c| match c.to_lowercase().next().unwrap_or(c) {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

/// Extrae la primera línea limpia de un prompt de usuario apta para sugerencia ghost-text.
pub fn extract_clean_phrase(raw: &str) -> Option<String> {
    let first_line = raw
        .split("\n\n[Adjuntos:")
        .next()
        .unwrap_or(raw)
        .lines()
        .next()
        .unwrap_or("")
        .trim();
    if first_line.is_empty()
        || first_line.starts_with('/')
        || first_line.starts_with("[Stop-Gate")
        || first_line.starts_with("[Cockpit")
    {
        return None;
    }
    let len = first_line.chars().count();
    if !(MIN_PHRASE_CHARS..=MAX_PHRASE_CHARS).contains(&len) {
        return None;
    }
    Some(first_line.to_string())
}

/// Calcula puntuación *frecency* (frecuencia × decaimiento por recencia).
pub fn frecency_score(count: u32, last_used_secs: u64, now_secs: u64) -> i32 {
    if count == 0 {
        return 0;
    }
    let age_secs = now_secs.saturating_sub(last_used_secs);
    let decay_mult = if age_secs < 86_400 {
        4 // < 24h
    } else if age_secs < 86_400 * 7 {
        3 // < 7d
    } else if age_secs < 86_400 * 30 {
        2 // < 30d
    } else {
        1 // histórico: nunca desaparece
    };
    let capped = count.min(60) as i32;
    // Garantiza que incluso 1 uso reciente (+16) supere el orden alfabético plano,
    // mientras 10+ usos frecuentes escalan hasta ~+360 sin romper coincidencias exactas.
    capped * 3 * decay_mult + decay_mult * 2
}

pub fn usage_path_in(base_dir: &Path) -> PathBuf {
    base_dir.join("autocomplete_usage.json")
}

impl AutocompleteUsage {
    pub fn load() -> Self {
        Self::load_in(&app_data_dir())
    }

    pub fn load_in(base_dir: &Path) -> Self {
        let path = usage_path_in(base_dir);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        self.save_in(&app_data_dir());
    }

    /// Persiste de forma asíncrona y coalescida en segundo plano sin bloquear el hilo de UI.
    pub fn save_async(&self) {
        static TX: std::sync::OnceLock<std::sync::mpsc::Sender<AutocompleteUsage>> =
            std::sync::OnceLock::new();
        let tx = TX.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<AutocompleteUsage>();
            let _ = std::thread::Builder::new()
                .name("cockpit-ac-usage".into())
                .spawn(move || {
                    while let Ok(mut latest) = rx.recv() {
                        while let Ok(newer) = rx.try_recv() {
                            latest = newer;
                        }
                        latest.save();
                    }
                });
            tx
        });
        let _ = tx.send(self.clone());
    }

    pub fn save_in(&self, base_dir: &Path) {
        let path = usage_path_in(base_dir);
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            let _ = atomic_write_bytes(&path, &bytes);
        }
    }

    pub fn record_slash(&mut self, name: &str) {
        self.record_slash_at(name, now_unix_secs());
    }

    pub fn record_slash_at(&mut self, name: &str, now_secs: u64) {
        let key = name.trim().trim_start_matches('/').to_ascii_lowercase();
        if key.is_empty() || key.len() > 80 {
            return;
        }
        let entry = self.slash.entry(key).or_insert(UsageEntry {
            count: 0,
            last_used_secs: now_secs,
        });
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
        prune_usage_map(&mut self.slash, MAX_SLASH_ENTRIES, now_secs);
    }

    pub fn record_file(&mut self, rel_path: &str) {
        self.record_file_at(rel_path, now_unix_secs());
    }

    pub fn record_file_at(&mut self, rel_path: &str, now_secs: u64) {
        let key = rel_path
            .trim()
            .trim_start_matches('@')
            .replace('\\', "/")
            .to_ascii_lowercase();
        if key.is_empty() || key.len() > 260 {
            return;
        }
        let entry = self.files.entry(key).or_insert(UsageEntry {
            count: 0,
            last_used_secs: now_secs,
        });
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
        prune_usage_map(&mut self.files, MAX_FILE_ENTRIES, now_secs);
    }

    pub fn record_phrase(&mut self, raw_prompt: &str, project_dir: &str) {
        self.record_phrase_at(raw_prompt, project_dir, now_unix_secs());
    }

    pub fn record_phrase_at(&mut self, raw_prompt: &str, project_dir: &str, now_secs: u64) {
        let Some(clean) = extract_clean_phrase(raw_prompt) else {
            return;
        };
        let key = fold_spanish(&clean);
        let entry = self.phrases.entry(key).or_insert(PhraseEntry {
            text: clean.clone(),
            count: 0,
            last_used_secs: now_secs,
            project_dir: project_dir.to_string(),
        });
        entry.text = clean;
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
        if !project_dir.is_empty() {
            entry.project_dir = project_dir.to_string();
        }
        prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
    }

    pub fn slash_bonus(&self, name: &str, now_secs: u64) -> i32 {
        let key = name.trim().trim_start_matches('/').to_ascii_lowercase();
        self.slash
            .get(&key)
            .map_or(0, |e| frecency_score(e.count, e.last_used_secs, now_secs))
    }

    pub fn file_bonus(&self, rel_path: &str, now_secs: u64) -> i32 {
        let key = rel_path.replace('\\', "/").to_ascii_lowercase();
        self.files
            .get(&key)
            .map_or(0, |e| frecency_score(e.count, e.last_used_secs, now_secs))
    }

    /// Devuelve el mejor sufijo ghost-text desde frases persistidas por *frecency*,
    /// dando prioridad suave al proyecto actual sin ocultar frases muy usadas.
    pub fn best_phrase_match(
        &self,
        folded_query: &str,
        query_chars: usize,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        let mut best: Option<(i32, String)> = None;
        for (folded_key, entry) in &self.phrases {
            let line_chars = entry.text.chars().count();
            if line_chars <= query_chars + 2 {
                continue;
            }
            if !folded_key.starts_with(folded_query) {
                continue;
            }
            let suffix: String = entry.text.chars().skip(query_chars).collect();
            if suffix.is_empty() {
                continue;
            }
            let same_proj_bonus = if !active_project_dir.is_empty()
                && entry.project_dir == active_project_dir
            {
                24
            } else {
                0
            };
            let score = frecency_score(entry.count, entry.last_used_secs, now_secs) + same_proj_bonus;
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, suffix));
            }
        }
        best
    }
}

fn prune_usage_map(map: &mut HashMap<String, UsageEntry>, max_entries: usize, now_secs: u64) {
    if map.len() <= max_entries {
        return;
    }
    let mut ranked: Vec<(String, i32)> = map
        .iter()
        .map(|(k, v)| (k.clone(), frecency_score(v.count, v.last_used_secs, now_secs)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let keep: std::collections::HashSet<String> = ranked
        .into_iter()
        .take(max_entries)
        .map(|(k, _)| k)
        .collect();
    map.retain(|k, _| keep.contains(k));
}

fn prune_phrase_map(map: &mut HashMap<String, PhraseEntry>, max_entries: usize, now_secs: u64) {
    if map.len() <= max_entries {
        return;
    }
    let mut ranked: Vec<(String, i32)> = map
        .iter()
        .map(|(k, v)| (k.clone(), frecency_score(v.count, v.last_used_secs, now_secs)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let keep: std::collections::HashSet<String> = ranked
        .into_iter()
        .take(max_entries)
        .map(|(k, _)| k)
        .collect();
    map.retain(|k, _| keep.contains(k));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frecency_ranks_frequent_and_recent_above_stale() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        usage.record_slash_at("agenda", now - 86_400 * 40);
        for _ in 0..5 {
            usage.record_slash_at("pin", now - 60);
        }
        usage.record_slash_at("undo", now - 3600);
        assert!(usage.slash_bonus("pin", now) > usage.slash_bonus("undo", now));
        assert!(usage.slash_bonus("undo", now) > usage.slash_bonus("agenda", now));
        assert_eq!(usage.slash_bonus("never-used", now), 0);
    }

    #[test]
    fn phrase_matching_folds_accents_and_persists_roundtrip() {
        let root = std::env::temp_dir().join(format!("ac-usage-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let now = 1_800_000_000u64;

        let mut usage = AutocompleteUsage::default();
        usage.record_phrase_at("Revisión rápida de Blender", "/proj/a", now - 7200);
        for _ in 0..4 {
            usage.record_phrase_at("Revisa el edificio en Blender y Roblox", "/proj/a", now - 30);
        }
        usage.record_file_at("crates\\ui\\src\\app\\sidebar.rs", now - 10);
        usage.save_in(&root);

        let loaded = AutocompleteUsage::load_in(&root);
        assert!(loaded.file_bonus("crates/ui/src/app/sidebar.rs", now) > 0);
        let q = fold_spanish("revisa");
        let (_, suffix) = loaded
            .best_phrase_match(&q, "revisa".chars().count(), "/proj/a", now)
            .expect("should match frequent phrase");
        assert_eq!(suffix, " el edificio en Blender y Roblox");

        let _ = std::fs::remove_dir_all(&root);
    }
}
