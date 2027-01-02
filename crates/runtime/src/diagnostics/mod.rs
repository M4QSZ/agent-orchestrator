//! Almacenamiento y análisis local del detector de errores de Cockpit.
//!
//! Persiste fallos técnicos exactos junto al contexto del turno en `diagnostics.jsonl`
//! para que sobrevivan reinicios sin consumir tokens ni invocar modelos de IA.

pub(crate) mod canva;
mod classify;
mod classify_cockpit;
mod compact;
mod guard;
pub use guard::run_mcp_guard;
mod recovery;
mod recovery_summary;
mod redact;
pub use recovery::{clear_recovery, queue_recovery};
pub(crate) use recovery::append_recovery;
mod report;
mod store;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cockpit_tools;

use serde::{Deserialize, Serialize};

pub use classify::{FailureKind, classify, classify_failure, prefer_failure_text, reclassify};
pub use compact::{format_compact_report, is_workspace_boundary, sanitize_error_snippet};
pub use redact::{redact_entry, redact_secrets};
pub use report::{HumanSummary, humanize_entry};
pub use store::{
    append, append_async, clear, clear_recovery_async, delete, load_recent, path,
    queue_recovery_async,
};

/// Categoría funcional de un error registrado en el detector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    /// Llamada a subagente delegada bloqueada o fallida (p. ej. política de aprobación).
    Delegation,
    /// Errores del puente o consultas de Supabase, separados del resto.
    Supabase,
    /// Comando bloqueado por el perfil de permisos configurado.
    Permission,
    /// Cualquier otro fallo técnico de un motor o herramienta externa.
    Agent,
}

impl Category {
    /// Etiqueta legible en español para la interfaz de usuario.
    pub fn label(self) -> &'static str {
        match self {
            Category::Delegation => "Delegación",
            Category::Supabase => "Supabase",
            Category::Permission => "Permisos bloqueados",
            Category::Agent => "Agente / herramienta",
        }
    }
}

/// Entrada individual de diagnóstico persistida como una línea JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub timestamp: String,
    pub category: Category,
    pub engine: String,
    pub model: String,
    pub mode: String,
    pub project: String,
    pub tool: Option<String>,
    pub arguments: Option<String>,
    /// Mensaje de error exacto reportado por la CLI o servidor MCP.
    pub message: String,
    /// Prompt del usuario del turno donde ocurrió el fallo.
    pub turn_prompt: String,
    pub exit_code: Option<i32>,
    pub raw_tail: Vec<String>,
}
