//! Crate autónomo de autocompletado predictivo bilingüe (ES/EN), gramática,
//! autocorrección, frecency y modelo estadístico Kneser-Ney (`$0`, `<0.2 ms`).
//!
//! Compila en paralelo con `orchestrator-core` y `orchestrator-runtime` y usa versión
//! interna fija (`0.1.0`) para mantener caché caliente en CI/Release.

pub(crate) mod io_support;

pub mod autocomplete_usage;
pub mod predictive;
