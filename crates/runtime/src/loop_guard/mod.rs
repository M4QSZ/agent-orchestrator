//! Detector de bucles, cortacircuitos y freno temprano de degeneración de streams ($0 tokens).
//! Opera completamente fuera del LLM para detener llamadas repetitivas y razonamientos circulares
//! antes de desperdiciar cuota.

mod normalize;
mod stream_guard;
mod thinking_guard;
mod tool_guard;

#[cfg(test)]
mod tests;

pub use normalize::normalize_error_signature;
pub use stream_guard::{MidStreamGuard, StreamRepetitionGuard};
pub use thinking_guard::{ConsecutiveFailGuard, ThinkingLoopGuard};
pub use tool_guard::{GuardVerdict, LoopGuard};
