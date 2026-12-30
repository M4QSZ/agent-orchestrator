//! Monitor de recursos del sistema (CPU/RAM/disco), cola FIFO de comandos entre procesos,
//! límites dinámicos de hardware, permisos de subagentes y procesos de terminal activos.
//!
//! El muestreo de CPU/RAM/disco funciona de forma nativa sin procesos externos en
//! Windows, Linux y macOS mediante `sysinfo`.

mod host_limits;
mod performance;
pub use performance::performance_snapshot;
mod metrics;
mod process_helpers;
mod processes;
mod queue;
mod subagent;

#[cfg(test)]
mod tests;

pub use host_limits::{
    CRITICAL_RAM_FREE_GB, EXCLUSIVE_BRIDGES, HostLimits, compute_host_limits, current_ram_gb,
    host_limits_cached,
};
pub(crate) use metrics::limits as configured_limits;
pub use metrics::{
    Resources, Thresholds, for_path, is_low_disk_pressure, persisted_snapshot, snapshot, start,
};
pub use process_helpers::path_within_workspace;
pub use processes::{
    ActiveTerminalProcess, TerminalProcessSource, active_terminal_processes,
    active_terminal_processes_scoped, active_threads_with_child_work, stop_terminal_process,
};
pub use queue::{
    parallel_chats, set_parallel_chats, jobs_for_thread, cancel_for_thread, submit_for_thread, terminal_status_for_thread,
    ActiveAgentPgidGuard, HeavyPermit, PermitDenied, QueuedCommand, cancel, jobs, kill_pid_tree,
    prune_old_jobs, reap_agent_pgid, reap_all_active_agent_groups,
    reap_orphaned_agent_groups_from_dead_cockpit, register_active_agent_pgid, submit,
    terminal_status, try_permit, try_permit_detailed, wait_permit,
};
pub(crate) use queue::{kill_process_tree, bridge_job, bridge_jobs, bridge_thread};
pub use subagent::{
    SubagentAdmitOutcome, SubagentPermit, exclusive_bridges_for_spec,
    exclusive_bridges_for_spec_with_mode, is_heavy_local_task, is_heavy_local_task_for_spec,
    try_subagent_permit, try_subagent_permit_scoped,
};
