//! Motor predictivo Stage 0 (`$0`, `<0.2 ms`) de Cockpit 2026:
//! - [`TurnPredictionIndex`]: índice inmutable por turno (`Arc`) con preguntas, símbolos,
//!   vocabulario de dominio multi-turno, archivos recientes (`modified_files` + `diff_files` + `analyzed_files`),
//!   entidades del workspace, resumen de error (Rust/TS/C#/Python) y último comando.
//! - [`entities`]: índice `$0` de entidades de workspace (repos, proyectos, crates, skills, ramas,
//!   puentes MCP, modelos, presets, hilos, equipos remotos y símbolos) para `@` y *ghost-text*.
//! - [`templates`]: minería e instanciación multi-candidato de plantillas con slots
//!   (`{FILE}`, `{CMD}`, `{SYM}`, `{ERR}`, `{REPO}`, `{SKILL}`, `{BRANCH}`, `{BRIDGE}`, `{MODEL}`).
//! - `eval` (`#[cfg(test)]`): harness offline de métricas KSR, Precision@Show y latencia p99.

pub mod autocorrect;
pub mod base_ngrams;
pub mod calibration;
pub mod custom_vocab;
pub mod en_lexicon;
pub mod entities;
pub mod es_lexicon;
pub mod index;
pub mod lang_guard;
mod lang_guard_tables;
pub mod lm;
pub mod morphology;
pub mod spanish_grammar;
pub mod templates;
pub mod turn_extract;

#[cfg(test)]
mod eval;

pub use autocorrect::{
    AutocorrectMatch, SuggestionChip, autocorrect_committed_word, suggest_word_corrections,
};
pub use base_ngrams::{predict_base_ngram, predict_obvious_phrase_after_word};
pub use calibration::{
    PredictiveStyleProfile, SuggestionTier, TierCalibrationEntry, passes_interaction_cost_gate,
};
pub use entities::{
    EntityKind, MentionEntity, WorkspaceEntityIndex, WorkspaceFileEntry, detect_entity_cue,
};
pub use index::{TurnPredictionIndex, TurnPredictionInput};
pub use lang_guard::{
    is_english_only_prose_word, is_shared_dev_loanword, is_spanish_only_prose_word,
    suggestion_violates_language,
};
pub use lm::{BilingualLm, Lang, LmPrediction, SessionCache};
pub use morphology::{inflect_partial_verb, lemmatize_verb, verb_forms_for_lemma};
pub use spanish_grammar::{
    MAX_GHOST_CLAUSE_CHARS, analyze_word_morph, bilingual_grammar_score, english_grammar_score,
    english_sentence_tense_coherence, extract_reusable_clauses, is_dangling_ghost_word,
    is_likely_typo, ngram_key_spanish, sentence_tense_coherence, spanish_grammar_score,
    trim_dangling_ghost_end, truncate_ghost_to_clause,
};
pub use templates::{
    MAX_TEMPLATE_ENTRIES, extract_template_pattern, extract_template_pattern_with_known,
    instantiate_template, match_template_for_draft,
};
