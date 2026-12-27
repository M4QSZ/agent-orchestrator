//! Hooks de ciclo de vida completo (`.cockpit/hooks.json`), Workspace Trust,
//! sandbox a nivel de SO, protección de archivos sensibles, guardrails deterministas SWE ($0),
//! escáner de prompt-injection y detector de deriva arquitectónica.

mod arch;
mod glob;
mod guardrails;
mod handlers;
mod lifecycle;
mod sandbox;
mod security;
pub mod source_size;
mod trust;

#[cfg(test)]
mod tests;

pub use arch::{ArchConfig, ArchRule, check_architecture_drift, load_arch_config};
pub use glob::{canonicalize_for_security, detect_hook_root, glob_matches, is_sensitive_path};
pub use guardrails::{
    audit_diff_reward_hacking, audit_diff_reward_hacking_text, check_reward_hacking_patch,
    check_swe_guardrails, is_test_file_path,
};
pub use handlers::{HookEvent, HookOutcome, LifecycleHook, run_lifecycle_hooks};
pub use lifecycle::{
    FileEditHook, HooksConfig, PreToolRule, check_pre_tool_use, load_hooks, run_on_file_edit,
};
pub use sandbox::{
    SandboxOutput, SandboxPolicy, run_sandboxed_command, sandbox_backend_name,
    sandbox_supports_fs_and_net_isolation,
};
pub use security::{
    RiskAssessment, RiskLevel, UntrustedSanitized, sanitize_and_fence_untrusted,
    scan_tool_poisoning, score_command_risk,
};
pub use trust::{
    TrustStatus, TrustedWorkspaceEntry, check_workspace_trust, check_workspace_trust_cached,
    check_workspace_trust_in, default_trust_store_path, hooks_file_sha256,
    is_workspace_trusted_for_execution, list_trusted_workspaces, normalize_workspace_key,
    trust_workspace, trust_workspace_in, untrust_workspace, untrust_workspace_in,
    workspace_has_executable_hooks,
};
