//! Aislamiento de ramas mediante Git Worktrees por chat/subagente con `CARGO_TARGET_DIR`
//! compartido (evita reconstrucciones multi-GB), además de diff interactivo, merge, PR y bisect.

mod bisect;
mod config;
mod diff;
mod git;
mod lifecycle;
mod publish;
mod quality;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub use bisect::bisect_in_worktree;
pub use config::{
    CockpitWorktreeConfig, HookCommandOutcome, WorktreeHookReport, load_cockpit_worktree_config,
};
pub use diff::{diff_summary, discard_diff_hunk};
pub use git::{
    checkout_branch, create_and_checkout_branch, current_branch, is_git_repo, list_local_branches,
    sanitize_slug,
};
pub use lifecycle::{create_pr_with_gh, create_worktree, merge_into_base, remove_worktree};
pub use publish::{
    GitFileSection, GitStatusEntry, MultibufferHunk, PrDraft, commit_and_push,
    create_pr_from_any_branch, detect_default_base_branch, draft_commit_and_pr_from_diff,
    list_partitioned_status, load_multibuffer_hunks, parse_multibuffer_hunks, stage_all,
    stage_file, unstage_file,
};
pub use quality::{audit_diff_for_test_gaming, run_quality_gate};

/// Metadatos de un worktree aislado creado por Cockpit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub repo_root: PathBuf,
    pub worktree_path: PathBuf,
    pub branch: String,
    pub base_branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_cargo_target: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bootstrap_report: Option<WorktreeHookReport>,
}

/// Estadísticas de líneas añadidas/eliminadas de un archivo dentro de un diff.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiffFileStat {
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
    pub status: String,
}

/// Resumen acotado de los cambios acumulados en un worktree o repositorio.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeDiffSummary {
    pub branch: String,
    pub base_branch: String,
    pub files: Vec<DiffFileStat>,
    pub total_additions: usize,
    pub total_deletions: usize,
    pub diff_excerpt: String,
}

/// Resultado determinista de `git bisect` ejecutado dentro de un worktree temporal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BisectReport {
    pub culprit_commit: String,
    pub subject: String,
    pub files_changed: Vec<String>,
    pub diff_excerpt: String,
}
