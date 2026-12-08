//! Cliente LSP bajo demanda (JSON-RPC 2.0 sobre stdio) con apagado automático por inactividad.
//!
//! Diseñado para equipos con poca memoria (16 GB): los servidores se inician al primer
//! `cockpit_lsp` para `(lenguaje, raíz_workspace)` y se cierran automáticamente tras
//! `COCKPIT_LSP_IDLE_SECS` (por defecto 180 s) sin uso.
//!
//! Lenguajes soportados:
//! - Luau / Lua (`.luau`, `.lua`) -> `luau-lsp lsp`
//! - Python (`.py`) -> `basedpyright-langserver --stdio` | `pyright-langserver --stdio` | `pylsp`
//! - TypeScript / JavaScript (`.ts`, `.tsx`, `.js`, `.jsx`) -> `typescript-language-server --stdio`
//! - Rust (`.rs`) -> `rust-analyzer`

mod language;
mod pool;
mod query;
mod session;
mod transport;

#[cfg(test)]
mod tests;

pub use language::LspLanguage;
pub use pool::{shutdown_all, status_report};
pub use query::{query, warm_diagnostics};

/// Cierra las sesiones LSP al terminar el puente MCP.
pub(crate) fn shutdown_all_sessions() {
    pool::shutdown_all();
}
