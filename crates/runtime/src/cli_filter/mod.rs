//! Filtro determinista de salidas CLI, plegado de stacktraces y logs (Drain-lite),
//! tickets `@spill`, inmunidad de compilador / memoria MERIT, shims en PATH y hooks de Claude Code.

mod claude_hook;
mod core;
mod drain;
mod immunity;
mod parsers;
mod shims;
mod spill;

#[cfg(test)]
mod tests;

pub use claude_hook::{
    build_claude_pre_tool_response, ensure_claude_settings_hook, rewrite_bash_command_for_filter,
    run_claude_pre_tool_hook,
};
pub use core::{DEFAULT_MAX_CHARS, FilteredOutput, filter_cli_output, fold_stacktraces};
pub use drain::fold_log_templates;
pub use immunity::{
    extract_compiler_errors, immunity_notes_for_file, merit_handoff_notes, recent_dead_ends,
    record_compiler_outcome, record_dead_end,
};
pub use shims::{
    cleaned_path_excluding_dir, cli_shims_dir, ensure_cli_shim_dir, prepend_cli_shims_to_path,
    resolve_real_program_excluding_dir, run_cli_filter_exec, should_filter_cli_command,
};
pub use spill::{resolve_spill_path, save_spill_ticket};
