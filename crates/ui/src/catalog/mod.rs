//! Catálogo de modelos de IA, resolución de niveles de esfuerzo, perfiles de hover y formato UI.

mod format;
mod hover_spec;
mod hover_spec_opencode;
mod models_data;
mod types;

pub use format::{
    compact_model_label, effort_label, fmt_tokens, fmt_tokens_short, kind_accent, kind_short,
};
pub use hover_spec::{model_hover_spec, model_hover_tooltip};
pub use models_data::MODELS;
pub use types::{ActiveModel, all_models_with_discovered, resolve_active_model};
