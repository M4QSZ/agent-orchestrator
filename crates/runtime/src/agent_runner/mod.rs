//! Lanzador y gestor de procesos para los agentes CLI (`Claude Code`, `Codex CLI`,
//! `Antigravity` y `OpenCode`) en modo headless asíncrono, PTY interactivo y subagente delegado.

mod agy_settings;
mod context_expand;
mod delegated;
mod delegated_capture;
mod headless;
mod invocation;
mod invocation_engines;
mod proxy;
mod pty;
mod resolve_cli;
mod stream_meta;
mod worktree_diff;

#[cfg(test)]
mod tests;

pub use context_expand::expand_at_context_in_prompt;
pub use delegated::run_delegated_subagent;
pub use headless::spawn_agent_headless;
pub use invocation::{
    build_headless_invocation, prompt_needs_optional_bridges,
    prompt_or_workspace_needs_optional_bridges,
};
#[allow(unused_imports)]
pub(crate) use proxy::cockpit_proxy_keys;
pub use proxy::{AgentInputCommand, DelegatedResult, RunningAgent, uses_cockpit_proxy};
pub use pty::spawn_agent_pty;
#[cfg(unix)]
pub(crate) use resolve_cli::find_unix_cli_path;
pub(crate) use resolve_cli::{augment_child_path, resolve_executable_for_pty};
pub(crate) use stream_meta::is_capture_media_path;
