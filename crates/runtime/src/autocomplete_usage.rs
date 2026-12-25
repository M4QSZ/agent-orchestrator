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
const MAX_BIGRAM_KEYS: usize = 512;
const MAX_TRIGRAM_KEYS: usize = 512;
const MAX_NEXT_WORDS_PER_KEY: usize = 6;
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
    #[serde(default)]
    pub dismiss_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NextWordEntry {
    pub word: String,
    pub count: u32,
    pub last_used_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutocompleteUsage {
    #[serde(default)]
    pub slash: HashMap<String, UsageEntry>,
    #[serde(default)]
    pub files: HashMap<String, UsageEntry>,
    #[serde(default)]
    pub phrases: HashMap<String, PhraseEntry>,
    #[serde(default)]
    pub next_word_bigrams: HashMap<String, Vec<NextWordEntry>>,
    #[serde(default)]
    pub next_word_trigrams: HashMap<String, Vec<NextWordEntry>>,
    /// Display spelling (preserving Spanish accents / capitalization) for folded bigram keys.
    #[serde(default)]
    pub bigram_display: HashMap<String, String>,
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

/// Detecta prompts sintéticos/automáticos de Cockpit que nunca deben contaminar la memoria predictiva.
pub fn is_synthetic_internal_prompt(raw: &str) -> bool {
    let trimmed = raw.trim_start();
    if trimmed.is_empty() {
        return true;
    }
    let prefixes = [
        "[Stop-Gate",
        "[Cockpit",
        "[Corrección en vivo",
        "[Correccion en vivo",
        "[Maratón",
        "[Maraton",
        "[Android",
        "[iOS",
        "[Remote",
        "[Timer",
        "[Auto-resume",
        "### Cockpit · Bugs",
        "Continúa exactamente la tarea pendiente",
        "Continua exactamente la tarea pendiente",
        "Recuperación automática tras hang silencioso",
        "Recuperacion automatica tras hang silencioso",
        "Continúa el turno interrumpido",
        "Continua el turno interrumpido",
        "Continue silently from the last verified step",
        "Continue from the last verified step",
        "Analiza las imágenes o archivos adjuntos.",
        "Analiza las imagenes o archivos adjuntos.",
        "Analyze the attached images",
    ];
    prefixes.iter().any(|p| {
        trimmed.len() >= p.len()
            && trimmed.is_char_boundary(p.len())
            && trimmed[..p.len()].eq_ignore_ascii_case(p)
    })
}

/// Evita persistir secretos, claves API o hashes largos en `autocomplete_usage.json`.
pub fn contains_secret_or_pii(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    if [
        "-----begin ",
        "bearer ",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "xoxb-",
        "xoxp-",
        "aiza",
        "sk-ant-",
        "sk-proj-",
        "sb_secret_",
        "akia",
    ]
    .iter()
    .any(|needle| low.contains(needle))
    {
        return true;
    }
    for tok in text.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.');
        if clean.starts_with("sk-") && clean.len() >= 20 {
            return true;
        }
        if clean.starts_with("eyJ") && clean.matches('.').count() >= 2 && clean.len() >= 30 {
            return true;
        }
        if clean.len() >= 32 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
            return true;
        }
    }
    false
}

/// Detecta automáticamente si el borrador actual está en español o inglés (priorizando siempre
/// las palabras que el usuario está escribiendo sobre el idioma de la interfaz).
pub fn detect_draft_prefer_spanish(
    draft: &str,
    last_ai_text: &str,
    ui_prefer_spanish: bool,
) -> bool {
    let trimmed = draft.trim();
    if !trimmed.is_empty() {
        if trimmed.chars().any(|c| {
            matches!(
                c,
                '¿' | '¡' | 'ñ' | 'Ñ' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú'
            )
        }) {
            return true;
        }
        let mut es_hits = 0i32;
        let mut en_hits = 0i32;
        const ES_CUES: &[&str] = &[
            "revisa", "explica", "corrige", "arregla", "agrega", "anade", "actualiza",
            "elimina", "quita", "busca", "muestra", "crea", "haz", "corre", "ejecuta",
            "compila", "verifica", "comprueba", "optimiza", "refactoriza", "resume",
            "continua", "aplica", "revierte", "analiza", "mejora", "cambia", "ayudame",
            "puedes", "quiero", "dame", "dime", "por", "para", "con", "sin", "como",
            "donde", "cuando", "cual", "esto", "esta", "estos", "los", "las", "del",
            "una", "uno", "que", "archivo", "archivos", "cambios", "pruebas", "fallo",
            "problema", "codigo", "paso", "si",
        ];
        const EN_CUES: &[&str] = &[
            "fix", "review", "explain", "add", "update", "remove", "delete", "check",
            "run", "build", "test", "tests", "refactor", "optimize", "debug", "search",
            "find", "show", "create", "make", "please", "can", "could", "would", "should",
            "what", "why", "how", "where", "when", "which", "the", "this", "that", "these",
            "those", "with", "without", "for", "from", "into", "about", "help", "write",
            "summarize", "continue", "apply", "revert", "commit", "push", "branch", "file",
            "files", "issue", "changes", "code", "step", "yes", "don't", "doesn't",
            "can't", "won't", "it's", "i'm", "let's", "we're", "you", "your", "our",
        ];
        for raw_tok in trimmed.split_whitespace().take(12) {
            let tok = fold_spanish(clean_word_token(raw_tok));
            if tok.len() < 2 {
                continue;
            }
            if ES_CUES.contains(&tok.as_str()) {
                es_hits += 2;
            }
            if EN_CUES.contains(&tok.as_str()) {
                en_hits += 2;
            }
        }
        if es_hits == en_hits
            && let Some(last) = trimmed.split_whitespace().last()
        {
            let folded_last = fold_spanish(clean_word_token(last));
            if folded_last.chars().count() >= 3 {
                let es_p = ES_CUES.iter().any(|w| w.starts_with(&folded_last));
                let en_p = EN_CUES.iter().any(|w| w.starts_with(&folded_last));
                if es_p && !en_p {
                    es_hits += 1;
                } else if en_p && !es_p {
                    en_hits += 1;
                }
            }
        }
        if es_hits != en_hits {
            return es_hits > en_hits;
        }
    }
    if !last_ai_text.is_empty() {
        let ai_sample: String = last_ai_text.chars().take(1_200).collect();
        let ai_low = ai_sample.to_lowercase();
        let ai_es = ai_low.contains('¿')
            || ai_low.contains(" los ")
            || ai_low.contains(" para ")
            || ai_low.contains(" cambios");
        let ai_en = ai_low.contains(" the ")
            || ai_low.contains(" changes ")
            || ai_low.contains(" would you ");
        if ai_es != ai_en {
            return ai_es;
        }
    }
    ui_prefer_spanish
}

/// Extrae la primera línea limpia de un prompt de usuario apta para sugerencia ghost-text.
pub fn extract_clean_phrase(raw: &str) -> Option<String> {
    if is_synthetic_internal_prompt(raw) {
        return None;
    }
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
        || is_synthetic_internal_prompt(first_line)
        || contains_secret_or_pii(first_line)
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
        let mut usage: Self = serde_json::from_str(&raw).unwrap_or_default();
        // Self-heal legacy poisoned caches by purging internal Cockpit synthetic prompts & secrets.
        usage.phrases.retain(|_, entry| {
            !is_synthetic_internal_prompt(&entry.text) && !contains_secret_or_pii(&entry.text)
        });
        usage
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
        if let Ok(bytes) = serde_json::to_vec(self) {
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
        if is_synthetic_internal_prompt(raw_prompt) || contains_secret_or_pii(raw_prompt) {
            return;
        }
        if let Some(clean) = extract_clean_phrase(raw_prompt) {
            let key = fold_spanish(&clean);
            let entry = self.phrases.entry(key).or_insert(PhraseEntry {
                text: clean.clone(),
                count: 0,
                last_used_secs: now_secs,
                project_dir: project_dir.to_string(),
                dismiss_count: 0,
            });
            entry.text = clean;
            entry.count = entry.count.saturating_add(1);
            entry.last_used_secs = now_secs;
            entry.dismiss_count = entry.dismiss_count.saturating_sub(1);
            if !project_dir.is_empty() {
                entry.project_dir = project_dir.to_string();
            }
            prune_phrase_map(&mut self.phrases, MAX_PHRASE_ENTRIES, now_secs);
        }
        // Learn n-grams even from multi-line or >160-char prompts (capped at 600 chars, split on sentences).
        let body = raw_prompt.split("\n\n[Adjuntos:").next().unwrap_or(raw_prompt);
        let sample: String = body.chars().take(600).collect();
        if !sample.trim_start().starts_with('/') {
            self.learn_ngrams(&sample, now_secs);
        }
    }

    /// Penaliza una sugerencia rechazada explícitamente con `Esc` para que deje de insistir.
    pub fn record_dismiss(&mut self, draft: &str, dismissed_suffix: &str) {
        let full = format!("{}{}", draft.trim_start(), dismissed_suffix);
        let key = fold_spanish(full.trim());
        if let Some(entry) = self.phrases.get_mut(&key) {
            entry.dismiss_count = entry.dismiss_count.saturating_add(1).min(12);
        }
    }

    /// Aprende transiciones de palabras (bigramas y trigramas) respetando límites de oración
    /// y manteniendo límites estrictos de memoria (`MAX_BIGRAM_KEYS` / `MAX_TRIGRAM_KEYS` × `MAX_NEXT_WORDS_PER_KEY`).
    fn learn_ngrams(&mut self, clean_text: &str, now_secs: u64) {
        for segment in clean_text.split(['\n', '.', '!', '?', ';']) {
            let seg = segment.trim();
            if seg.is_empty() || seg.starts_with('/') || is_synthetic_internal_prompt(seg) {
                continue;
            }
            let words: Vec<WordSpan<'_>> = extract_word_spans(seg)
                .into_iter()
                .filter(|w| is_valid_ngram_word(w.raw))
                .collect();
            if words.len() < 2 {
                continue;
            }
            for w in &words {
                let entry = self
                    .bigram_display
                    .entry(w.folded.clone())
                    .or_insert_with(|| w.raw.to_string());
                if !w.raw.chars().all(|c| !c.is_lowercase() && c.is_alphabetic()) {
                    *entry = w.raw.to_string();
                }
            }
            for pair in words.windows(2) {
                upsert_next_word(
                    &mut self.next_word_bigrams,
                    pair[0].folded.clone(),
                    pair[1].raw,
                    now_secs,
                );
            }
            for triple in words.windows(3) {
                let key = format!("{} {}", triple[0].folded, triple[1].folded);
                upsert_next_word(&mut self.next_word_trigrams, key, triple[2].raw, now_secs);
            }
        }
        prune_ngram_map(&mut self.next_word_bigrams, MAX_BIGRAM_KEYS, now_secs);
        prune_ngram_map(&mut self.next_word_trigrams, MAX_TRIGRAM_KEYS, now_secs);
        if self.bigram_display.len() > MAX_BIGRAM_KEYS * 2 {
            self.bigram_display
                .retain(|k, _| self.next_word_bigrams.contains_key(k));
        }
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

    /// Tier 1: Devuelve el mejor sufijo ghost-text por prefijo exacto/sin tildes desde frases
    /// persistidas ordenadas por *frecency*, priorizando suavemente el proyecto actual.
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
            let dismiss_penalty = (entry.dismiss_count as i32).saturating_mul(45);
            let score = frecency_score(entry.count, entry.last_used_secs, now_secs)
                + same_proj_bonus
                - dismiss_penalty;
            if score <= 0 {
                continue;
            }
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, suffix));
            }
        }
        best
    }

    /// Tier 2: Coincidencia por similitud (palabras omitidas, typos de distancia 1 en palabras >=4,
    /// prefijos por palabra y continuación por ancla de últimas 2–3 palabras en mitad de una frase).
    pub fn suggest_similar_phrase(
        &self,
        draft: &str,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        if self.phrases.is_empty() {
            return None;
        }
        let phrases: Vec<(String, i32)> = self
            .phrases
            .values()
            .map(|entry| {
                let same_proj_bonus = if !active_project_dir.is_empty()
                    && entry.project_dir == active_project_dir
                {
                    24
                } else {
                    0
                };
                let base = frecency_score(entry.count, entry.last_used_secs, now_secs)
                    + same_proj_bonus;
                (entry.text.clone(), base)
            })
            .collect();
        suggest_similar_in_phrases(draft, &phrases)
    }

    /// Combina Tier 1 (prefijo exacto/sin tildes) y Tier 2 (similitud / ancla en mitad de frase).
    pub fn suggest_phrase(
        &self,
        draft: &str,
        active_project_dir: &str,
        now_secs: u64,
    ) -> Option<(i32, String)> {
        let trimmed = draft.trim_start();
        let query_chars = trimmed.chars().count();
        if query_chars >= 3 {
            let folded = fold_spanish(trimmed);
            if let Some(hit) =
                self.best_phrase_match(&folded, query_chars, active_project_dir, now_secs)
            {
                return Some(hit);
            }
        }
        self.suggest_similar_phrase(trimmed, active_project_dir, now_secs)
    }

    /// Predictor Markov personal (trigramas -> bigramas + *frecency*):
    /// a partir de las últimas 1–2 palabras del borrador (o una palabra parcial tras otra conocida),
    /// encadena de forma voraz 1–4 palabras probables devolviendo el sufijo ghost-text exacto.
    pub fn predict_next_phrase(&self, draft: &str, now_secs: u64) -> Option<String> {
        if self.next_word_bigrams.is_empty() && self.next_word_trigrams.is_empty() {
            return None;
        }
        let trimmed = draft.trim_start();
        if trimmed.is_empty() {
            return None;
        }
        let ends_with_space = trimmed.ends_with(char::is_whitespace);
        let spans = extract_word_spans(trimmed);
        if spans.is_empty() {
            return None;
        }

        let mut used_folded = std::collections::HashSet::<String>::new();
        for s in spans.iter().rev().take(3) {
            used_folded.insert(s.folded.clone());
        }

        if ends_with_space {
            let mut prev1 = spans.last()?.folded.clone();
            let mut prev2 = if spans.len() >= 2 {
                Some(spans[spans.len() - 2].folded.clone())
            } else {
                None
            };
            let mut chain: Vec<String> = Vec::with_capacity(4);
            for step in 0..4 {
                let Some((word, from_trigram, strong_bigram)) =
                    self.pick_best_next_word(prev2.as_deref(), &prev1, None, now_secs)
                else {
                    break;
                };
                if step > 0 && !from_trigram && !strong_bigram {
                    break;
                }
                let folded_w = fold_spanish(&word);
                if !used_folded.insert(folded_w.clone()) {
                    break;
                }
                chain.push(word);
                prev2 = Some(prev1);
                prev1 = folded_w;
            }
            (!chain.is_empty()).then(|| chain.join(" "))
        } else {
            let partial = spans.last()?;
            let partial_chars = partial.raw.chars().count();
            if partial_chars == 0 {
                return None;
            }
            if spans.len() < 2 {
                // Single partial word >= 2 chars: match a learned bigram key prefix and chain next words.
                if partial_chars < 2 {
                    return None;
                }
                let mut best_key: Option<(i32, &str)> = None;
                for (key, entries) in &self.next_word_bigrams {
                    if key.chars().count() <= partial_chars || !key.starts_with(&partial.folded) {
                        continue;
                    }
                    let top_sc = entries
                        .iter()
                        .map(|e| frecency_score(e.count, e.last_used_secs, now_secs))
                        .max()
                        .unwrap_or(0);
                    if best_key.as_ref().is_none_or(|(b, _)| top_sc > *b) {
                        best_key = Some((top_sc, key.as_str()));
                    }
                }
                let (_, matched_key) = best_key?;
                let display_word = self
                    .bigram_display
                    .get(matched_key)
                    .map(String::as_str)
                    .unwrap_or(matched_key);
                let word_suffix: String = display_word.chars().skip(partial_chars).collect();
                if word_suffix.is_empty() {
                    return None;
                }
                used_folded.insert(matched_key.to_string());
                let mut cur_prev2: Option<String> = None;
                let mut cur_prev1 = matched_key.to_string();
                let mut rest: Vec<String> = Vec::with_capacity(3);
                for step in 0..3 {
                    let Some((word, from_trigram, strong_bigram)) =
                        self.pick_best_next_word(cur_prev2.as_deref(), &cur_prev1, None, now_secs)
                    else {
                        break;
                    };
                    if step > 0 && !from_trigram && !strong_bigram {
                        break;
                    }
                    let folded_w = fold_spanish(&word);
                    if !used_folded.insert(folded_w.clone()) {
                        break;
                    }
                    rest.push(word);
                    cur_prev2 = Some(cur_prev1);
                    cur_prev1 = folded_w;
                }
                return if rest.is_empty() {
                    Some(word_suffix)
                } else {
                    Some(format!("{word_suffix} {}", rest.join(" ")))
                };
            }
            let prev1 = spans[spans.len() - 2].folded.clone();
            let prev2 = if spans.len() >= 3 {
                Some(spans[spans.len() - 3].folded.clone())
            } else {
                None
            };
            let (first_word, _, _) = self.pick_best_next_word(
                prev2.as_deref(),
                &prev1,
                Some((&partial.folded, partial_chars)),
                now_secs,
            )?;
            let word_suffix: String = first_word.chars().skip(partial_chars).collect();
            if word_suffix.is_empty() {
                return None;
            }
            let first_folded = fold_spanish(&first_word);
            used_folded.insert(first_folded.clone());

            let mut cur_prev2 = Some(prev1);
            let mut cur_prev1 = first_folded;
            let mut rest: Vec<String> = Vec::with_capacity(3);
            for _ in 0..3 {
                let Some((word, from_trigram, strong_bigram)) =
                    self.pick_best_next_word(cur_prev2.as_deref(), &cur_prev1, None, now_secs)
                else {
                    break;
                };
                if !from_trigram && !strong_bigram {
                    break;
                }
                let folded_w = fold_spanish(&word);
                if !used_folded.insert(folded_w.clone()) {
                    break;
                }
                rest.push(word);
                cur_prev2 = Some(cur_prev1);
                cur_prev1 = folded_w;
            }
            if rest.is_empty() {
                Some(word_suffix)
            } else {
                Some(format!("{word_suffix} {}", rest.join(" ")))
            }
        }
    }

    fn pick_best_next_word(
        &self,
        prev2: Option<&str>,
        prev1: &str,
        partial_prefix: Option<(&str, usize)>,
        now_secs: u64,
    ) -> Option<(String, bool, bool)> {
        // 1. Trigram lookup first (higher context precision).
        if let Some(p2) = prev2 {
            let tri_key = format!("{p2} {prev1}");
            if let Some(entries) = self.next_word_trigrams.get(&tri_key)
                && let Some(best) = best_entry_matching(entries, partial_prefix, now_secs)
            {
                return Some((best.word.clone(), true, true));
            }
        }
        // 2. Backoff to bigram lookup.
        if let Some(entries) = self.next_word_bigrams.get(prev1)
            && let Some(best) = best_entry_matching(entries, partial_prefix, now_secs)
        {
            let strong = best.count >= 2 || entries.len() == 1;
            return Some((best.word.clone(), false, strong));
        }
        None
    }
}

/// Diccionario compacto curado de continuaciones naturales para desarrollo/Cockpit en español e inglés.
/// Prioridad más baja: solo se usa cuando `AutocompleteUsage` y el contexto del hilo no producen coincidencia.
const CURATED_DEV_PHRASES_ES: &[&str] = &[
    "revisa los cambios y corre los tests",
    "corrige el error y verifica con los tests",
    "arregla el fallo y vuelve a compilar",
    "explica cómo funciona este módulo paso a paso",
    "implementa esta funcionalidad con pruebas unitarias",
    "agrega pruebas unitarias para este cambio",
    "añade tests unitarios y verifica que pasen",
    "optimiza el rendimiento sin romper compatibilidad",
    "refactoriza este código para hacerlo más limpio",
    "resume los cambios realizados y el resultado de las pruebas",
    "busca dónde se define y usa este símbolo",
    "compila y ejecuta los tests del proyecto",
    "crea un plan paso a paso antes de editar",
    "actualiza la implementación y verifica con cargo test",
    "verifica que compila sin warnings y pasan los tests",
    "haz commit y push de los cambios",
    "muestra el diff de los cambios realizados",
    "analiza la causa raíz del problema",
    "debuggea este error y propón una solución",
    "mejora la legibilidad y cobertura de tests",
    "corre los tests y reporta el resultado",
    "comprueba que no haya regresiones",
];

const CURATED_DEV_PHRASES_EN: &[&str] = &[
    "fix the error and run the tests",
    "review the changes and run the tests",
    "explain how this module works step by step",
    "implement this feature with unit tests",
    "add unit tests for this change",
    "refactor this code to make it cleaner",
    "optimize performance without breaking compatibility",
    "summarize the changes made and test results",
    "search where this symbol is defined and used",
    "check that everything builds and tests pass",
    "verify with cargo test and report the output",
    "update the implementation and add unit tests",
    "create a step-by-step plan before editing",
    "run the unit tests and fix any failures",
    "build and verify there are no warnings",
    "debug this issue and identify the root cause",
    "improve readability and edge-case handling",
    "write unit tests covering the main edge cases",
    "commit and push these changes",
    "show the diff of the modified files",
    "analyze the root cause of this issue",
    "check for regressions across the workspace",
    "can you review this and suggest improvements",
    "please fix the failing tests and verify",
    "help me debug why this is failing",
    "how does this function handle edge cases",
    "what is causing this error and how do we fix it",
    "where is this symbol defined and called",
    "why does this fail under concurrent load",
    "let's make this faster and reduce memory usage",
    "clean up dead code and unused imports",
    "make sure it works on Windows, macOS, and Linux",
    "compare the performance before and after this change",
    "audit this module for bugs and security issues",
    "continue with the next pending step and verify",
    "revert the last change and try a simpler approach",
];

const CURATED_GENERAL_PHRASES_ES: &[&str] = &[
    "ayúdame a redactar un mensaje claro y breve",
    "resume este texto en 3 puntos clave",
    "explícame esto de forma sencilla paso a paso",
    "haz un plan paso a paso para organizar esto",
    "traduce esto al inglés de forma natural",
    "corrige la redacción y ortografía de este texto",
    "dame 3 opciones breves para responder",
    "compara los pros y contras de estas opciones",
];

const CURATED_GENERAL_PHRASES_EN: &[&str] = &[
    "help me write a clear and concise message",
    "summarize this text in 3 key bullet points",
    "explain this simply step by step",
    "create a step-by-step plan to organize this",
    "translate this into natural Spanish",
    "proofread and polish this text for clarity",
    "give me 3 short options to reply",
    "compare the pros and cons of these options",
    "can you make this shorter and more direct",
    "please draft a polite follow-up email",
];

fn match_curated_in_lists(trimmed: &str, trimmed_chars: usize, lists: &[&[&str]]) -> Option<String> {
    let folded_query = fold_spanish(trimmed);
    for &list in lists {
        for &phrase in list {
            let phrase_chars = phrase.chars().count();
            if phrase_chars <= trimmed_chars + 1 {
                continue;
            }
            let folded_phrase = fold_spanish(phrase);
            if folded_phrase.starts_with(&folded_query) {
                let suffix: String = phrase.chars().skip(trimmed_chars).collect();
                if !suffix.is_empty() {
                    return Some(suffix);
                }
            }
        }
    }
    const POLITE_PREFIXES: &[&str] = &[
        "please ",
        "can you ",
        "could you ",
        "por favor ",
        "puedes ",
    ];
    for &pol in POLITE_PREFIXES {
        if let Some(rest_folded) = folded_query.strip_prefix(pol) {
            let rest_chars = rest_folded.chars().count();
            if rest_chars >= 2 {
                for &list in lists {
                    for &phrase in list {
                        let phrase_chars = phrase.chars().count();
                        if phrase_chars <= rest_chars + 1 {
                            continue;
                        }
                        if fold_spanish(phrase).starts_with(rest_folded) {
                            let suffix: String = phrase.chars().skip(rest_chars).collect();
                            if !suffix.is_empty() {
                                return Some(suffix);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Devuelve una continuación curada (español o inglés) para arranque en frío (*cold start*)
/// tras 1 palabra + espacio o una palabra parcial de >= 2 caracteres, auto-detectando el idioma del borrador.
pub fn curated_fallback_suggestion(draft: &str, prefer_spanish: bool) -> Option<String> {
    let trimmed = draft.trim_start();
    let trimmed_chars = trimmed.chars().count();
    if trimmed_chars < 2 || trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let effective_es = detect_draft_prefer_spanish(trimmed, "", prefer_spanish);
    let lists: [&[&str]; 2] = if effective_es {
        [CURATED_DEV_PHRASES_ES, CURATED_DEV_PHRASES_EN]
    } else {
        [CURATED_DEV_PHRASES_EN, CURATED_DEV_PHRASES_ES]
    };
    match_curated_in_lists(trimmed, trimmed_chars, &lists)
}

/// Variante general (sin jerga técnica/dev) para Modo Simple y chats de asistente personal (ES + EN).
pub fn curated_general_fallback_suggestion(draft: &str, prefer_spanish: bool) -> Option<String> {
    let trimmed = draft.trim_start();
    let trimmed_chars = trimmed.chars().count();
    if trimmed_chars < 2 || trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let effective_es = detect_draft_prefer_spanish(trimmed, "", prefer_spanish);
    let lists: [&[&str]; 2] = if effective_es {
        [CURATED_GENERAL_PHRASES_ES, CURATED_GENERAL_PHRASES_EN]
    } else {
        [CURATED_GENERAL_PHRASES_EN, CURATED_GENERAL_PHRASES_ES]
    };
    match_curated_in_lists(trimmed, trimmed_chars, &lists)
}

#[derive(Debug, Clone)]
struct WordSpan<'a> {
    raw: &'a str,
    folded: String,
    end_byte: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordMatch {
    Exact,
    Prefix,
    Typo,
}

fn clean_word_token(raw: &str) -> &str {
    raw.trim_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | '¿' | '¡'
                | '(' | ')' | '[' | ']' | '{' | '}'
                | '"' | '\'' | '“' | '”' | '`' | '*'
        )
    })
}

fn is_valid_ngram_word(w: &str) -> bool {
    let char_len = w.chars().count();
    if w.is_empty()
        || char_len > 40
        || w.starts_with("http://")
        || w.starts_with("https://")
        || !w.chars().any(char::is_alphabetic)
    {
        return false;
    }
    if char_len >= 8 && w.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    true
}

fn extract_word_spans(text: &str) -> Vec<WordSpan<'_>> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ws_len: usize = text[i..]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        i += ws_len;
        if i >= bytes.len() {
            break;
        }
        let tok_len: usize = text[i..]
            .chars()
            .take_while(|c| !c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        let tok_start = i;
        let tok_end = i + tok_len;
        i = tok_end;

        let raw_tok = &text[tok_start..tok_end];
        let cleaned = clean_word_token(raw_tok);
        if cleaned.is_empty() {
            continue;
        }
        let offset_in_tok = cleaned.as_ptr() as usize - raw_tok.as_ptr() as usize;
        let end_byte = tok_start + offset_in_tok + cleaned.len();
        out.push(WordSpan {
            raw: cleaned,
            folded: fold_spanish(cleaned),
            end_byte,
        });
    }
    out
}

/// Damerau-Levenshtein <= 1 sin asignaciones en heap para palabras <= 48 caracteres.
fn edit_distance_le_1(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let mut abuf = ['\0'; 48];
    let mut bbuf = ['\0'; 48];
    let mut la = 0usize;
    for c in a.chars() {
        if la == abuf.len() {
            return false;
        }
        abuf[la] = c;
        la += 1;
    }
    let mut lb = 0usize;
    for c in b.chars() {
        if lb == bbuf.len() {
            return false;
        }
        bbuf[lb] = c;
        lb += 1;
    }
    if la.abs_diff(lb) > 1 {
        return false;
    }
    let ac = &abuf[..la];
    let bc = &bbuf[..lb];
    if la == lb {
        let mut i = 0;
        let mut diffs = 0;
        while i < la {
            if ac[i] != bc[i] {
                diffs += 1;
                if diffs > 1 {
                    return false;
                }
                if i + 1 < la && ac[i] == bc[i + 1] && ac[i + 1] == bc[i] {
                    i += 2;
                    continue;
                }
            }
            i += 1;
        }
        diffs <= 1
    } else {
        let (short, long) = if la < lb { (ac, bc) } else { (bc, ac) };
        let mut si = 0;
        let mut li = 0;
        let mut skipped = false;
        while si < short.len() && li < long.len() {
            if short[si] == long[li] {
                si += 1;
                li += 1;
            } else if !skipped {
                skipped = true;
                li += 1;
            } else {
                return false;
            }
        }
        true
    }
}

fn match_word(q: &str, cand: &str, allow_prefix: bool) -> Option<WordMatch> {
    if q == cand {
        return Some(WordMatch::Exact);
    }
    if allow_prefix && cand.starts_with(q) && cand.len() > q.len() {
        return Some(WordMatch::Prefix);
    }
    if q.chars().count() >= 4 && cand.chars().count() >= 4 && edit_distance_le_1(q, cand) {
        return Some(WordMatch::Typo);
    }
    None
}

fn is_stopword(w: &str) -> bool {
    matches!(
        w,
        "el" | "la"
            | "los"
            | "las"
            | "un"
            | "una"
            | "unos"
            | "unas"
            | "de"
            | "del"
            | "al"
            | "a"
            | "en"
            | "y"
            | "o"
            | "que"
            | "con"
            | "por"
            | "para"
            | "es"
            | "se"
            | "lo"
            | "le"
            | "su"
            | "mi"
            | "no"
            | "si"
            | "the"
            | "an"
            | "of"
            | "to"
            | "in"
            | "on"
            | "at"
            | "for"
            | "with"
            | "and"
            | "or"
            | "is"
            | "it"
            | "this"
            | "that"
    )
}

fn extract_continuation_suffix(
    text: &str,
    span: &WordSpan<'_>,
    last_q_folded: &str,
    last_match: WordMatch,
    ends_with_space: bool,
) -> Option<String> {
    if !ends_with_space && matches!(last_match, WordMatch::Prefix) {
        let q_chars = last_q_folded.chars().count();
        let word_rest: String = span.raw.chars().skip(q_chars).collect();
        let tail = text.get(span.end_byte..).unwrap_or("");
        let combined = format!("{word_rest}{tail}");
        return (combined.trim().chars().count() >= 2).then_some(combined);
    }
    let tail = text.get(span.end_byte..).unwrap_or("");
    if tail.trim().chars().count() < 3 {
        return None;
    }
    if ends_with_space {
        Some(tail.trim_start().to_string())
    } else if tail.starts_with(char::is_whitespace)
        || tail.starts_with([',', '.', ';', ':', '?', '!'])
    {
        Some(tail.to_string())
    } else {
        Some(format!(" {tail}"))
    }
}

/// Busca una continuación natural en una lista de frases `(texto, puntaje_base)` tolerando:
/// - palabras omitidas entre medias (ej. `"revisa errores"` -> `" y corre los tests"`),
/// - typos menores (distancia de edición 1 en palabras >= 4 caracteres) o prefijo por palabra,
/// - ancla en mitad de una frase (últimas 2–3 palabras del borrador coinciden en medio de una frase recordada).
pub fn suggest_similar_in_phrases(
    draft: &str,
    phrases: &[(String, i32)],
) -> Option<(i32, String)> {
    let trimmed_start = draft.trim_start();
    let ends_with_space = trimmed_start.ends_with(char::is_whitespace);
    let q_spans = extract_word_spans(trimmed_start);
    if q_spans.is_empty() {
        return None;
    }
    if q_spans.len() == 1 {
        let min_len = if ends_with_space { 3 } else { 4 };
        if q_spans[0].folded.chars().count() < min_len {
            return None;
        }
    }

    let mut best: Option<(i32, String)> = None;

    for (phrase_text, base_score) in phrases {
        let c_spans = extract_word_spans(phrase_text);
        if c_spans.len() < 2 {
            continue;
        }

        // Estrategia A: subsecuencia ordenada de tokens con saltos (<=2 palabras) y tolerancia a typos.
        let max_start = 3usize.min(c_spans.len().saturating_sub(1));
        for start_ix in 0..=max_start {
            let first_allow_prefix =
                (q_spans.len() == 1 && !ends_with_space) || q_spans[0].folded.chars().count() >= 3;
            let Some(first_m) = match_word(
                &q_spans[0].folded,
                &c_spans[start_ix].folded,
                first_allow_prefix,
            ) else {
                continue;
            };
            // Para 1 palabra exacta sin espacio, Tier 1 ya lo cubre mejor.
            if q_spans.len() == 1 && !ends_with_space && first_m == WordMatch::Exact {
                continue;
            }
            let mut exact_cnt = usize::from(first_m == WordMatch::Exact);
            let mut prefix_cnt = usize::from(first_m == WordMatch::Prefix);
            let mut typo_cnt = usize::from(first_m == WordMatch::Typo);
            let mut skipped = 0usize;
            let mut cur_ci = start_ix;
            let mut last_match = first_m;
            let mut all_ok = true;

            for (qi, q_tok) in q_spans.iter().enumerate().skip(1) {
                let is_last = qi + 1 == q_spans.len();
                let allow_prefix =
                    (is_last && !ends_with_space) || q_tok.folded.chars().count() >= 3;
                let search_end = (cur_ci + 3).min(c_spans.len().saturating_sub(1));
                let mut found: Option<(usize, WordMatch)> = None;
                for ci in (cur_ci + 1)..=search_end {
                    if let Some(m) = match_word(&q_tok.folded, &c_spans[ci].folded, allow_prefix) {
                        found = Some((ci, m));
                        break;
                    }
                }
                if let Some((next_ci, m)) = found {
                    skipped += next_ci - cur_ci - 1;
                    cur_ci = next_ci;
                    last_match = m;
                    match m {
                        WordMatch::Exact => exact_cnt += 1,
                        WordMatch::Prefix => prefix_cnt += 1,
                        WordMatch::Typo => typo_cnt += 1,
                    }
                } else {
                    all_ok = false;
                    break;
                }
            }

            let max_typos = (q_spans.len() / 2).max(1);
            if all_ok
                && typo_cnt <= max_typos
                && let Some(suffix) = extract_continuation_suffix(
                    phrase_text,
                    &c_spans[cur_ci],
                    &q_spans[q_spans.len() - 1].folded,
                    last_match,
                    ends_with_space,
                )
            {
                let score = base_score
                    + 120
                    + (exact_cnt as i32 * 22)
                    + (prefix_cnt as i32 * 12)
                    - (typo_cnt as i32 * 18)
                    - (skipped as i32 * 10)
                    - (start_ix as i32 * 8);
                if best.as_ref().is_none_or(|(b, _)| score > *b) {
                    best = Some((score, suffix));
                }
                break;
            }
        }

        // Estrategia B: continuación por ancla de las últimas 2–3 palabras en mitad de la frase.
        if q_spans.len() >= 2 {
            for anchor_len in [3usize, 2usize] {
                if q_spans.len() < anchor_len || c_spans.len() <= anchor_len {
                    continue;
                }
                let anchor = &q_spans[q_spans.len() - anchor_len..];
                if anchor_len == 2 && anchor.iter().all(|w| is_stopword(&w.folded)) {
                    continue;
                }
                let max_window_start = c_spans.len() - anchor_len;
                for start in 0..max_window_start {
                    let mut typos = 0usize;
                    let mut last_m = WordMatch::Exact;
                    let mut matched = true;
                    for k in 0..anchor_len {
                        let is_last = k + 1 == anchor_len;
                        let allow_prefix = is_last && !ends_with_space;
                        if let Some(m) = match_word(
                            &anchor[k].folded,
                            &c_spans[start + k].folded,
                            allow_prefix,
                        ) {
                            if m == WordMatch::Typo {
                                typos += 1;
                                if typos > 1 {
                                    matched = false;
                                    break;
                                }
                            }
                            last_m = m;
                        } else {
                            matched = false;
                            break;
                        }
                    }
                    if matched {
                        let end_ci = start + anchor_len - 1;
                        if let Some(suffix) = extract_continuation_suffix(
                            phrase_text,
                            &c_spans[end_ci],
                            &anchor[anchor_len - 1].folded,
                            last_m,
                            ends_with_space,
                        ) {
                            let score = base_score + 90 + (anchor_len as i32 * 30)
                                - (typos as i32 * 18);
                            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                                best = Some((score, suffix));
                            }
                        }
                    }
                }
            }
        }
    }

    best
}

fn best_entry_matching<'a>(
    entries: &'a [NextWordEntry],
    partial_prefix: Option<(&str, usize)>,
    now_secs: u64,
) -> Option<&'a NextWordEntry> {
    let mut best: Option<(i32, &NextWordEntry)> = None;
    for e in entries {
        if let Some((folded_pref, pref_chars)) = partial_prefix {
            if e.word.chars().count() <= pref_chars {
                continue;
            }
            if !fold_spanish(&e.word).starts_with(folded_pref) {
                continue;
            }
        }
        let sc = frecency_score(e.count, e.last_used_secs, now_secs);
        if best.as_ref().is_none_or(|(b, _)| sc > *b) {
            best = Some((sc, e));
        }
    }
    best.map(|(_, e)| e)
}

fn upsert_next_word(
    map: &mut HashMap<String, Vec<NextWordEntry>>,
    key: String,
    next_word: &str,
    now_secs: u64,
) {
    let next_folded = fold_spanish(next_word);
    let list = map.entry(key).or_default();
    if let Some(existing) = list.iter_mut().find(|e| fold_spanish(&e.word) == next_folded) {
        existing.count = existing.count.saturating_add(1);
        existing.last_used_secs = now_secs;
        if !next_word.chars().all(|c| !c.is_lowercase() && c.is_alphabetic()) {
            existing.word = next_word.to_string();
        }
    } else {
        list.push(NextWordEntry {
            word: next_word.to_string(),
            count: 1,
            last_used_secs: now_secs,
        });
    }
    if list.len() > MAX_NEXT_WORDS_PER_KEY {
        list.sort_by(|a, b| {
            frecency_score(b.count, b.last_used_secs, now_secs)
                .cmp(&frecency_score(a.count, a.last_used_secs, now_secs))
        });
        list.truncate(MAX_NEXT_WORDS_PER_KEY);
    }
}

fn prune_ngram_map(
    map: &mut HashMap<String, Vec<NextWordEntry>>,
    max_keys: usize,
    now_secs: u64,
) {
    if map.len() <= max_keys {
        return;
    }
    let mut ranked: Vec<(String, i32)> = map
        .iter()
        .map(|(k, list)| {
            let best_sc = list
                .iter()
                .map(|e| frecency_score(e.count, e.last_used_secs, now_secs))
                .max()
                .unwrap_or(0);
            (k.clone(), best_sc)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let keep: std::collections::HashSet<String> = ranked
        .into_iter()
        .take(max_keys)
        .map(|(k, _)| k)
        .collect();
    map.retain(|k, _| keep.contains(k));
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

    #[test]
    fn similar_phrase_matches_skipped_words_typos_and_partial_last_word() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        usage.record_phrase_at("revisa los errores y corre los tests", "/proj/a", now - 20);
        usage.record_phrase_at("revisa los errores y corre los tests", "/proj/a", now - 10);

        // Skipped word ("los")
        let (_, sfx) = usage
            .suggest_similar_phrase("revisa errores", "/proj/a", now)
            .expect("should match with skipped word");
        assert_eq!(sfx, " y corre los tests");

        // With trailing space -> no double leading space
        let (_, sfx_sp) = usage
            .suggest_similar_phrase("revisa errores ", "/proj/a", now)
            .expect("should match with trailing space");
        assert_eq!(sfx_sp, "y corre los tests");

        // Partial last word after skipped word
        let (_, sfx_part) = usage
            .suggest_similar_phrase("revisa err", "/proj/a", now)
            .expect("should complete partial word + tail");
        assert_eq!(sfx_part, "ores y corre los tests");

        // Typo (transposition / edit distance 1 on >=4 char word)
        let (_, sfx_typo) = usage
            .suggest_similar_phrase("revsia los errores", "/proj/a", now)
            .expect("should tolerate edit distance 1 typo");
        assert_eq!(sfx_typo, " y corre los tests");
    }

    #[test]
    fn similar_phrase_continues_from_mid_phrase_anchor_and_ignores_stopword_anchors() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        usage.record_phrase_at(
            "siempre corre los tests antes de subir al PR",
            "/proj/a",
            now - 10,
        );
        usage.record_phrase_at("el estado de la ventana principal", "/proj/a", now - 5);

        let (_, sfx) = usage
            .suggest_similar_phrase("por favor corre los tests", "/proj/a", now)
            .expect("should anchor on last 3 words mid-phrase");
        assert_eq!(sfx, " antes de subir al PR");

        // Pure stopword 2-word anchor ("de la") should not fire noisy mid-phrase matches
        assert!(
            usage
                .suggest_similar_phrase("cambia algo de la", "/proj/a", now)
                .is_none()
        );
    }

    #[test]
    fn markov_ngram_predicts_next_phrase_and_partial_word_with_trigram_priority() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        for _ in 0..3 {
            usage.record_phrase_at("corre los tests de integracion ahora", "/proj/a", now - 10);
        }
        usage.record_phrase_at("abre los archivos del proyecto", "/proj/a", now - 5);

        // Trigram ("corre los" -> "tests ...") beats bigram ("los" -> "archivos")
        let pred = usage
            .predict_next_phrase("corre los ", now)
            .expect("should predict next phrase after trailing space");
        assert!(
            pred.starts_with("tests de integracion"),
            "expected trigram chain, got: {pred}"
        );

        // Partial word completion after known previous words
        let part = usage
            .predict_next_phrase("corre los te", now)
            .expect("should complete partial word + chain");
        assert!(
            part.starts_with("sts de"),
            "expected partial word completion + chain, got: {part}"
        );

        // Cycle prevention: repeating words should never loop infinitely
        usage.record_phrase_at("alpha beta alpha beta alpha", "/proj/a", now);
        let cyc = usage.predict_next_phrase("alpha ", now).unwrap_or_default();
        assert!(cyc.split_whitespace().count() <= 4);
    }

    #[test]
    fn serde_backwards_compat_and_ngram_memory_caps() {
        let legacy_json = r#"{
            "slash": {"undo": {"count": 2, "last_used_secs": 100}},
            "files": {"src/main.rs": {"count": 1, "last_used_secs": 100}},
            "phrases": {}
        }"#;
        let loaded: AutocompleteUsage =
            serde_json::from_str(legacy_json).expect("legacy JSON must deserialize cleanly");
        assert!(loaded.next_word_bigrams.is_empty());
        assert!(loaded.next_word_trigrams.is_empty());
        assert_eq!(loaded.slash.get("undo").map(|e| e.count), Some(2));

        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        // Feed > MAX_BIGRAM_KEYS distinct words and > MAX_NEXT_WORDS_PER_KEY continuations
        for i in 0..600 {
            let prompt = format!("seedword next{i} tail{i} extra{i}");
            usage.record_phrase_at(&prompt, "/proj", now + i as u64);
        }
        assert!(usage.next_word_bigrams.len() <= MAX_BIGRAM_KEYS);
        assert!(usage.next_word_trigrams.len() <= MAX_TRIGRAM_KEYS);
        if let Some(entries) = usage.next_word_bigrams.get("seedword") {
            assert!(entries.len() <= MAX_NEXT_WORDS_PER_KEY);
        }
    }

    #[test]
    fn markov_predicts_after_single_word_space_and_single_partial_word() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        for _ in 0..3 {
            usage.record_phrase_at("compila el proyecto en release", "/proj/a", now - 10);
        }

        // 1 word + trailing space
        let after_space = usage
            .predict_next_phrase("compila ", now)
            .expect("should predict after 1 word + trailing space");
        assert!(
            after_space.starts_with("el proyecto"),
            "unexpected prediction after 1 word + space: {after_space}"
        );

        // Single partial word >= 2 chars (no space yet)
        let partial = usage
            .predict_next_phrase("comp", now)
            .expect("should predict from single partial word >= 2 chars");
        assert!(
            partial.starts_with("ila el proyecto"),
            "unexpected partial word prediction: {partial}"
        );
    }

    #[test]
    fn curated_fallback_covers_spanish_and_english_without_double_spaces() {
        // Spanish: 1 word + trailing space
        let es_space = curated_fallback_suggestion("revisa ", true)
            .expect("should suggest Spanish continuation after 1 word + space");
        assert!(!es_space.starts_with(' '), "must not start with space: {es_space:?}");
        assert!(es_space.contains("tests"), "got: {es_space}");

        // Spanish: partial word >= 2 chars with/without accent
        let es_part = curated_fallback_suggestion("ex", true)
            .expect("should suggest Spanish continuation for 2-char partial word");
        assert!(es_part.starts_with("plica "), "got: {es_part}");
        let es_accent = curated_fallback_suggestion("añ", true)
            .expect("should match accented Spanish starter");
        assert!(es_accent.starts_with("ade "), "got: {es_accent}");

        // English: 1 word + trailing space and 2-char partial word
        let en_space = curated_fallback_suggestion("fix ", false)
            .expect("should suggest English continuation after 1 word + space");
        assert!(!en_space.starts_with(' '), "must not start with space: {en_space:?}");
        assert!(en_space.contains("tests"), "got: {en_space}");

        let en_part = curated_fallback_suggestion("im", false)
            .expect("should suggest English continuation for 2-char partial word");
        assert!(en_part.starts_with("plement "), "got: {en_part}");

        // Bilingual fallback works even when UI prefers Spanish
        let en_in_es_ui = curated_fallback_suggestion("debug ", true)
            .expect("should fall back to English curated phrase when Spanish has no match");
        assert!(en_in_es_ui.contains("root cause"), "got: {en_in_es_ui}");

        // Slash commands never trigger curated fallback
        assert!(curated_fallback_suggestion("/ex", true).is_none());
    }

    #[test]
    fn synthetic_prompts_and_secrets_never_poison_predictive_memory_and_en_autodetects() {
        let now = 1_800_000_000u64;
        let mut usage = AutocompleteUsage::default();
        for bad in [
            "[Corrección en vivo del usuario]\ncambia esto",
            "Continúa exactamente la tarea pendiente desde donde se detuvo al alcanzar el límite.",
            "Recuperación automática tras hang silencioso (1/2). Verifica lo ya escrito.",
            "Analiza las imágenes o archivos adjuntos.",
            "### Cockpit · Bugs (1)",
            "use token ghp_1234567890abcdef1234567890abcdef",
        ] {
            usage.record_phrase_at(bad, "/proj/a", now);
        }
        assert!(usage.phrases.is_empty());
        assert!(usage.next_word_bigrams.is_empty());

        // English auto-detection works even when UI prefers Spanish
        assert!(!detect_draft_prefer_spanish("please fix the ", "", true));
        assert!(!detect_draft_prefer_spanish("can you explain ", "", true));
        assert!(detect_draft_prefer_spanish("revisa los cambios", "", false));
        assert!(detect_draft_prefer_spanish("qué pasó con ", "", false));

        // Polite English prefix triggers English curated completion even in Spanish UI
        let en_polite = curated_fallback_suggestion("please fix ", true)
            .expect("should suggest English completion after polite prefix");
        assert!(en_polite.contains("tests"), "got: {en_polite}");

        // General non-dev curated fallback works in both English & Spanish
        let gen_en = curated_general_fallback_suggestion("help me ", true).expect("general EN");
        assert!(gen_en.contains("message"), "got: {gen_en}");
        let gen_es = curated_general_fallback_suggestion("resume ", false).expect("general ES");
        assert!(gen_es.contains("puntos"), "got: {gen_es}");

        // Single-word Markov preserves Spanish accents
        for _ in 0..2 {
            usage.record_phrase_at("revisión completa del módulo", "/proj/a", now);
        }
        let acc = usage.predict_next_phrase("revi", now).expect("accented single word");
        assert!(acc.starts_with("sión"), "expected accented suffix, got: {acc}");
    }
}
