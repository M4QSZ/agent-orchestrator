//! Motor predictivo Stage 0 (`$0`, `<0.2 ms`) de Cockpit 2026:
//! - [`TurnPredictionIndex`]: índice inmutable por turno (`Arc`) con preguntas, símbolos,
//!   vocabulario de dominio, archivos recientes (`modified_files` + `diff_files` + `analyzed_files`),
//!   resumen de error (turno / terminal embebida) y último comando.
//! - [`templates`]: minería e instanciación segura de plantillas con slots
//!   (`{FILE}`, `{CMD}`, `{SYM}`, `{ERR}`).
//! - `eval` (`#[cfg(test)]`): harness offline de métricas KSR, Precision@Show y latencia p99.

pub mod index;
pub mod templates;

#[cfg(test)]
mod eval;

pub use index::{TurnPredictionInput, TurnPredictionIndex};
pub use templates::{
    MAX_TEMPLATE_ENTRIES, extract_template_pattern, instantiate_template,
    match_template_for_draft,
};
