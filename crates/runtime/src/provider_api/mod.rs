//! APIs opcionales de proveedores externos (OpenAI Decisions, TypeSafe Jev, Gemini y Gmail).
//!
//! Todos los tokens se leen exclusivamente desde variables de entorno del proceso local
//! y nunca se hardcodean en el binario ni en el repositorio.
//!
//! Estructura del módulo:
//! - [`http`]: transporte HTTPS seguro vía `curl` (con control de proxy y aislamiento de secretos).
//! - [`decisions`]: clasificador calibrado de tareas (`decide`).
//! - [`gemini`]: planificación compacta (`gemini_plan`) y chat directo (`gemini_chat`).
//! - [`gmail`]: búsqueda acotada de metadatos en Gmail API (`gmail_search`).

mod decisions;
mod gemini;
mod gmail;
mod http;
pub mod local_ai;
pub mod universal;

#[cfg(test)]
mod tests;

pub use decisions::{Decision, decide};
pub use gemini::{
    GEMINI_CHAT_DEFAULT_MODEL, GEMINI_CHAT_MODELS, GeminiChatMessage, GeminiChatResponse,
    gemini_chat, gemini_plan,
};
pub use gmail::gmail_search;
pub use local_ai::{
    LocalAiEngine, LocalEngineStatus, LocalModelEntry, discover_local_ai_engines,
    is_loopback_http_url,
};
pub use universal::{
    ExternalProviderConfig, UniversalChatMessage, UniversalChatResponse, UniversalProtocol,
    builtin_provider_presets, load_custom_providers, universal_chat, upsert_custom_provider,
    validate_provider_base_url,
};
