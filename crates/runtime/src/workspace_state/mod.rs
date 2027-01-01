//! Persistencia tolerante a apagones y reinicios del espacio de trabajo de Cockpit.
//!
//! Divide el estado en un índice ligero (`workspace_index.json`), transcripciones
//! incrementales por hilo (`sessions/<id>.jsonl`), borradores inmediatos del compositor
//! (`composer_draft.txt`), espejos entre equipos (`peer_mirrors/`), respaldos rotativos
//! y recuperación automática desde historiales locales de CLIs (Antigravity, Codex, Claude).

mod backups;
mod bg_persist;
mod cargo_prune;
mod cleanup;
mod index_backups;
mod io;
mod mirrors;
mod rate_limit;
mod recovery;
mod recovery_agy;
mod recovery_claude;
mod recovery_codex;
mod shared_snapshot;
mod split_store;
mod sqlite_store;
mod storage_opt;
mod types;

#[cfg(test)]
mod cargo_prune_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_blackout;
#[cfg(test)]
mod tests_recovery;

pub use bg_persist::{
    flush_workspace_state_durable, save_app_settings_async, save_composer_draft_async,
    save_history_edit_async, save_shared_workspace_state_async,
    save_shared_workspace_state_durable_async, save_workspace_state_async,
    save_workspace_state_durable_async,
};
pub use shared_snapshot::{
    SharedThreadTurns, SharedTurn, SharedWorkspaceSnapshot, invalidate_persisted_turn_ack,
    with_persisted_turn_acks,
};
pub use cargo_prune::{CargoPruneReport, prune_after_release_build, prune_suite_cargo_targets};
pub use cleanup::cleanup_app_data;
pub use io::{
    atomic_write_bytes, atomic_write_bytes_durable, backups_dir_in, compact_state_for_disk,
    composer_draft_path, load_composer_draft, load_composer_draft_from, load_workspace_state_from,
    peer_mirrors_dir_in, save_composer_draft, save_composer_draft_to, save_workspace_state_to,
    sessions_dir_in, sessions_trash_dir_in, workspace_index_bak_path_in, workspace_index_path,
    workspace_state_path,
};
pub use mirrors::{
    load_all_peer_mirrors_in, load_peer_mirror_in, merge_workspace_threads, save_peer_mirror_in,
};
pub use rate_limit::{
    RATE_LIMIT_RESUME_MARGIN_SECS, parse_explicit_rate_limit_reset_utc,
    parse_explicit_rate_limit_reset_utc_at, parse_rate_limit_resume_utc,
    parse_rate_limit_resume_utc_at,
};
pub use recovery::{recover_cli_threads, recover_cli_threads_in};
pub use split_store::{
    load_workspace_state, load_workspace_state_in, save_split_workspace_state_in,
    save_workspace_state, save_workspace_state_durable,
};
pub use sqlite_store::{
    load_thread_turns_page_sqlite_in, load_workspace_sqlite_in, save_workspace_sqlite_in,
    workspace_db_path_in,
};
pub mod spaces;
pub use types::{
    ARCHIVE_RETENTION_DAYS, AppDataCleanupReport, CliRecoveryResult, MergeReport, ProjectSection,
    SavedAttachment, SavedMarathonState, SavedModelSelection, SavedModifiedFile, SavedQueuedPrompt,
    SavedThread, SavedTurn, SavedUsageTotals, SavedWindowBounds, SavedWorkspaceState, TRASH_RETENTION_DAYS, TodoItem,
    TrashedProject, purge_expired_workspace_items, retention_days_remaining,
};
