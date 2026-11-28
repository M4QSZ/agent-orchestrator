//! Hooks ligeros de ciclo de vida (`.cockpit/hooks.json`), protección de archivos sensibles,
//! guardrails deterministas SWE ($0), escáner de prompt-injection y detector de deriva arquitectónica.

mod arch;
mod glob;
mod guardrails;
mod lifecycle;
mod security;

#[cfg(test)]
mod tests;

pub use arch::{ArchConfig, ArchRule, check_architecture_drift, load_arch_config};
pub use glob::{detect_hook_root, glob_matches, is_sensitive_path};
pub use guardrails::check_swe_guardrails;
pub use lifecycle::{
    FileEditHook, HooksConfig, PreToolRule, check_pre_tool_use, load_hooks, run_on_file_edit,
};
pub use security::{
    RiskAssessment, RiskLevel, UntrustedSanitized, sanitize_and_fence_untrusted,
    scan_tool_poisoning, score_command_risk,
};
