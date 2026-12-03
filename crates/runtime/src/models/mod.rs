//! Registro dinámico de modelos y auto-descubrimiento en vivo desde los CLIs instalados.
//!
//! Persiste `custom-models.json` y `discovered-models.json` en la carpeta de datos de la app
//! para que nuevos modelos aparezcan automáticamente sin recompilar Cockpit.

mod config_jsonc;
mod parse_cli;
mod parse_opencode;
mod refresh;
mod store;

#[cfg(test)]
mod tests;

pub(crate) use config_jsonc::read_opencode_connected_providers;
#[cfg(test)]
pub(crate) use config_jsonc::read_opencode_providers;
pub use parse_cli::{
    parse_agy_models_output, parse_claude_discovered_models, parse_claude_model_catalog_json,
    parse_codex_models_cache,
};
pub(crate) use parse_opencode::google_free_model;
pub use parse_opencode::parse_opencode_models_output;
pub use refresh::{refresh_discovered_models, refresh_discovered_models_with_options};
pub use store::{
    CustomModel, DiscoveredModel, DiscoveredModelsCache, concrete_cli_model_id, discovered_path,
    has_authoritative_discovery, load_custom_models, load_discovered_cache, load_discovered_models,
    remove_custom_model, resolve_live_engine_model, save_custom_models, save_discovered_cache,
    upsert_custom_model,
};
