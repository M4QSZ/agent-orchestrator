//! Vocabulario personal editable del usuario (`<app_data_dir>/custom_vocab.txt`, `$0`, `<1 µs`).
//!
//! Permite añadir términos propios, jerga de dominio o nombres de productos mediante
//! `/vocab add <palabras...>` o editando el archivo directamente (1 palabra/término por línea).
//! Alimenta tanto el completado predictivo (`completion.rs`) como el autocorrector (`autocorrect`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime};

use crate::autocomplete_usage::fold_spanish;
use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const MAX_CUSTOM_WORDS: usize = 4_096;
const STAT_REFRESH_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Default)]
struct CustomVocabCache {
    loaded_path: PathBuf,
    mtime: Option<SystemTime>,
    last_stat_check: Option<Instant>,
    /// Display words in user order (preserving accents/casing).
    words: Vec<String>,
    /// `(folded_word, display_word)` sorted by folded key for `O(log N)` prefix lookup.
    by_folded: Vec<(String, String)>,
    known_folded: HashSet<String>,
}

fn cache_cell() -> &'static RwLock<CustomVocabCache> {
    static CELL: OnceLock<RwLock<CustomVocabCache>> = OnceLock::new();
    CELL.get_or_init(|| RwLock::new(CustomVocabCache::default()))
}

pub fn custom_vocab_path_in(base_dir: &Path) -> PathBuf {
    base_dir.join("custom_vocab.txt")
}

pub fn custom_vocab_path() -> PathBuf {
    custom_vocab_path_in(&app_data_dir())
}

fn clean_vocab_entry(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_matches(|c: char| matches!(c, ',' | ';' | '"' | '\'' | '`' | '.' | '(' | ')' | '[' | ']'));
    let char_len = trimmed.chars().count();
    if !(2..=48).contains(&char_len) || trimmed.starts_with('#') {
        return None;
    }
    if trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    if !trimmed
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '\'' | '+'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn load_custom_vocab_in(base_dir: &Path) -> Vec<String> {
    let path = custom_vocab_path_in(base_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for line in raw.lines() {
        let stripped = line.split('#').next().unwrap_or("").trim();
        if let Some(word) = clean_vocab_entry(stripped) {
            let folded = fold_spanish(&word);
            if seen.insert(folded) {
                out.push(word);
                if out.len() >= MAX_CUSTOM_WORDS {
                    break;
                }
            }
        }
    }
    out
}

fn save_custom_vocab_in(base_dir: &Path, words: &[String]) -> Result<(), String> {
    let mut body = String::from(
        "# Vocabulario personal de Cockpit (1 palabra por línea · ES/EN · editable o vía /vocab add)\n",
    );
    for w in words {
        body.push_str(w);
        body.push('\n');
    }
    atomic_write_bytes(&custom_vocab_path_in(base_dir), body.as_bytes()).map_err(|e| e.to_string())
}

fn rebuild_cache(cache: &mut CustomVocabCache, path: PathBuf, mtime: Option<SystemTime>, words: Vec<String>) {
    let mut by_folded = Vec::with_capacity(words.len());
    let mut known_folded = HashSet::with_capacity(words.len());
    for w in &words {
        let f = fold_spanish(w);
        known_folded.insert(f.clone());
        by_folded.push((f, w.clone()));
    }
    by_folded.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    cache.loaded_path = path;
    cache.mtime = mtime;
    cache.last_stat_check = Some(Instant::now());
    cache.words = words;
    cache.by_folded = by_folded;
    cache.known_folded = known_folded;
}

fn ensure_loaded_in(base_dir: &Path) {
    let path = custom_vocab_path_in(base_dir);
    if let Ok(guard) = cache_cell().read()
        && guard.loaded_path == path
        && guard
            .last_stat_check
            .is_some_and(|t| t.elapsed() < STAT_REFRESH_INTERVAL)
    {
        return;
    }
    let mtime = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    if let Ok(mut guard) = cache_cell().write() {
        if guard.loaded_path == path && guard.mtime == mtime {
            guard.last_stat_check = Some(Instant::now());
            return;
        }
        let words = load_custom_vocab_in(base_dir);
        rebuild_cache(&mut guard, path, mtime, words);
    }
}

pub fn add_custom_words_in(base_dir: &Path, raw: &str) -> Result<Vec<String>, String> {
    let mut words = load_custom_vocab_in(base_dir);
    let mut by_key: HashMap<String, usize> = words
        .iter()
        .enumerate()
        .map(|(i, w)| (fold_spanish(w), i))
        .collect();
    let mut added = Vec::new();
    for tok in raw.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';')) {
        if let Some(word) = clean_vocab_entry(tok) {
            let folded = fold_spanish(&word);
            if let Some(&ix) = by_key.get(&folded) {
                if words[ix] != word {
                    words[ix] = word.clone();
                    added.push(word);
                }
            } else if words.len() < MAX_CUSTOM_WORDS {
                by_key.insert(folded, words.len());
                words.push(word.clone());
                added.push(word);
            }
        }
    }
    save_custom_vocab_in(base_dir, &words)?;
    let path = custom_vocab_path_in(base_dir);
    let mtime = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    if let Ok(mut guard) = cache_cell().write() {
        rebuild_cache(&mut guard, path, mtime, words);
    }
    Ok(added)
}

pub fn remove_custom_words_in(base_dir: &Path, raw: &str) -> Result<Vec<String>, String> {
    let targets: HashSet<String> = raw
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'))
        .filter_map(clean_vocab_entry)
        .map(|w| fold_spanish(&w))
        .collect();
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let existing = load_custom_vocab_in(base_dir);
    let mut kept = Vec::with_capacity(existing.len());
    let mut removed = Vec::new();
    for w in existing {
        if targets.contains(&fold_spanish(&w)) {
            removed.push(w);
        } else {
            kept.push(w);
        }
    }
    save_custom_vocab_in(base_dir, &kept)?;
    let path = custom_vocab_path_in(base_dir);
    let mtime = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    if let Ok(mut guard) = cache_cell().write() {
        rebuild_cache(&mut guard, path, mtime, kept);
    }
    Ok(removed)
}

pub fn add_custom_words(raw: &str) -> Result<Vec<String>, String> {
    add_custom_words_in(&app_data_dir(), raw)
}

pub fn remove_custom_words(raw: &str) -> Result<Vec<String>, String> {
    remove_custom_words_in(&app_data_dir(), raw)
}

pub fn list_custom_words() -> Vec<String> {
    ensure_loaded_in(&app_data_dir());
    cache_cell()
        .read()
        .map(|g| g.words.clone())
        .unwrap_or_default()
}

pub fn is_known_custom_word(folded: &str) -> bool {
    ensure_loaded_in(&app_data_dir());
    cache_cell()
        .read()
        .is_ok_and(|g| g.known_folded.contains(folded))
}

pub fn prefix_matches(folded_prefix: &str, max_scan: usize) -> Vec<String> {
    if max_scan == 0 || folded_prefix.is_empty() {
        return Vec::new();
    }
    ensure_loaded_in(&app_data_dir());
    let Ok(guard) = cache_cell().read() else {
        return Vec::new();
    };
    let start = guard
        .by_folded
        .partition_point(|(f, _)| f.as_str() < folded_prefix);
    let mut out = Vec::new();
    for (f, disp) in &guard.by_folded[start..] {
        if !f.starts_with(folded_prefix) {
            break;
        }
        if f.len() > folded_prefix.len() {
            out.push(disp.clone());
            if out.len() >= max_scan {
                break;
            }
        }
    }
    out
}

pub fn all_words_for_autocorrect() -> Vec<String> {
    list_custom_words()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_vocab_add_list_remove_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("cockpit_vocab_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let added = add_custom_words_in(&tmp, "M4QSZ, pathtracer; hiperparámetro").unwrap();
        assert_eq!(added.len(), 3);
        let loaded = load_custom_vocab_in(&tmp);
        assert!(loaded.iter().any(|w| w == "hiperparámetro"));
        let removed = remove_custom_words_in(&tmp, "hiperparametro").unwrap();
        assert_eq!(removed, vec!["hiperparámetro".to_string()]);
        assert_eq!(load_custom_vocab_in(&tmp).len(), 2);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
