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
#[cfg(any(target_os = "windows", test))]
pub(crate) use shims::refresh_windows_cli_shims_in;
pub use shims::{
    SHIMMED_CLI_TOOLS, cleaned_path_excluding_dir, cli_shims_dir, ensure_cli_shim_dir,
    prepend_cli_shims_to_path, resolve_real_program_excluding_dir, run_cli_filter_exec,
    should_filter_cli_command,
};
pub use spill::{resolve_spill_path, save_spill_ticket};

/// Preserve the MCP response shape and every job's completion fields. Cutting a
/// serialized JSON document can strand clients in a polling loop after exit.
pub(crate) fn job_status_text(mut status: serde_json::Value, tool: &str) -> String {
    let raw = status.to_string();
    const BUDGET: usize = 3_500;
    if raw.len() <= BUDGET {
        return raw;
    }
    let list = if status.is_array() {
        &mut status
    } else {
        &mut status["jobs"]
    };
    let Some(jobs) = list.as_array_mut() else {
        return raw;
    };
    // Metadata can exceed the target for a full list. Keep every ID and state.
    let per_job = (BUDGET / jobs.len().max(1)).saturating_sub(260).max(320);
    for job in jobs {
        let cmd_hint = job
            .get("command")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        let mut remaining = per_job;
        for key in ["command", "output", "tail"] {
            let Some(serde_json::Value::String(text)) = job.get_mut(key) else {
                continue;
            };
            let limit = if key == "command" {
                (per_job / 3).max(160)
            } else {
                // Leave room for the end of the log after the spill link.
                remaining.max(320)
            };
            if key != "command" && text.len() > limit {
                let filtered = core::filter_cli_output(cmd_hint.as_deref(), text, Some(limit));
                if filtered.text.len() < text.len() {
                    *text = filtered.text;
                }
            }
            if text.len() > limit {
                *text = spill::cap_text(text, limit);
            }
            remaining = remaining.saturating_sub(text.len());
        }
    }
    let result = status.to_string();
    crate::telemetry::record_token_saving("cli_filter", raw.len(), result.len(), tool);
    result
}
