//! Descubrimiento y detención de procesos de terminal activos asociados al workspace o hilo.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use super::process_helpers::{
    compact_command_label, is_excluded_process, is_shell_wrapper, is_workspace_script_runner,
    normalized_exe_stem, path_within_workspace,
};
use super::queue::{job_path, jobs, kill_pid_tree};

/// Origen de un proceso mostrado en el monitor de terminales activas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalProcessSource {
    /// Gestionado por la cola de comandos de Cockpit (`pc_run_command_queued` o `/run`).
    QueuedJob { job_id: String, queued: bool },
    /// Proceso vivo del sistema operativo (hijo de un agente o script en el workspace).
    OsProcess { pid: u32 },
}

/// Descriptor compacto de un proceso o trabajo de terminal en curso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveTerminalProcess {
    pub key: String,
    pub label: String,
    pub command: String,
    pub cwd: Option<PathBuf>,
    pub thread_id: Option<String>,
    pub started_at: i64,
    pub pid: Option<u32>,
    pub source: TerminalProcessSource,
}

static PROC_SYS: OnceLock<Mutex<(System, Option<std::time::Instant>)>> = OnceLock::new();

fn lock_and_refresh_proc_sys() -> std::sync::MutexGuard<'static, (System, Option<std::time::Instant>)> {
    let mut guard = PROC_SYS
        .get_or_init(|| Mutex::new((System::new(), None)))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let should_refresh = guard
        .1
        .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(2500));
    if should_refresh {
        guard.0.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_cwd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        guard.1 = Some(std::time::Instant::now());
    }
    guard
}

/// Devuelve los `thread_id` de sesiones activas (`Trabajando`) que tienen al menos un proceso
/// hijo de compilación/script/shell vivo o un trabajo encolado en ejecución en su workspace.
/// Evita falsos positivos del watchdog cuando un CLI pausa su stream mientras espera a `cargo`/`rustc`/`gradle`.
pub fn active_threads_with_child_work() -> HashSet<String> {
    let self_pid = std::process::id();
    let now = chrono::Utc::now().timestamp();
    let sessions: Vec<(u32, String, PathBuf)> = crate::coordination::active_sessions()
        .into_iter()
        .filter(|s| {
            s.status == "Trabajando"
                && s.pid != 0
                && s.pid != self_pid
                && !s.thread_id.is_empty()
                && now.saturating_sub(s.heartbeat_at) <= 600
        })
        .map(|s| (s.pid, s.thread_id, s.working_dir))
        .collect();
    if sessions.is_empty() {
        return HashSet::new();
    }

    let mut busy: HashSet<String> = HashSet::new();
    let session_by_pid: HashMap<u32, &str> = sessions
        .iter()
        .map(|(pid, tid, _)| (*pid, tid.as_str()))
        .collect();

    let sys_guard = lock_and_refresh_proc_sys();
    let sys = &sys_guard.0;

    for job in jobs() {
        if job.state != "Ejecutando" || job_path(&job.id).with_extension("cancel").exists() {
            continue;
        }
        if let Some(pid) = job.pid
            && sys.process(Pid::from_u32(pid)).is_none()
            && now.saturating_sub(job.started_at.unwrap_or(job.submitted_at)) > 3
        {
            continue;
        }
        if let Some(tid) = job.thread_id {
            busy.insert(tid);
        }
    }

    let mut parent_of: HashMap<u32, u32> = HashMap::new();
    for (pid, proc_) in sys.processes() {
        if let Some(parent) = proc_.parent() {
            parent_of.insert(pid.as_u32(), parent.as_u32());
        }
    }

    for (pid_obj, proc_) in sys.processes() {
        let pid = pid_obj.as_u32();
        if pid == 0 || pid == self_pid || session_by_pid.contains_key(&pid) {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_string();
        let exe_stem = normalized_exe_stem(&name);
        if !is_workspace_script_runner(&exe_stem) && !is_shell_wrapper(&exe_stem) {
            continue;
        }
        let cmd_lower = if proc_.cmd().is_empty() {
            name.to_ascii_lowercase()
        } else {
            proc_
                .cmd()
                .iter()
                .map(|a| a.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase()
        };
        if is_excluded_process(&exe_stem, &cmd_lower) {
            continue;
        }
        let mut cur = pid;
        for _ in 0..16 {
            let Some(&parent) = parent_of.get(&cur) else {
                break;
            };
            if parent == 0 || parent == cur {
                break;
            }
            if let Some(&tid) = session_by_pid.get(&parent) {
                busy.insert(tid.to_string());
                break;
            }
            cur = parent;
        }
    }

    busy
}

/// Devuelve trabajos activos en cola más procesos del SO filtrados al workspace/hilo activo.
pub fn active_terminal_processes(
    workspace: Option<&Path>,
    active_thread_id: Option<&str>,
) -> Vec<ActiveTerminalProcess> {
    active_terminal_processes_scoped(workspace, active_thread_id, false)
}

/// Devuelve trabajos activos en cola más procesos del SO; cuando `include_all_cockpit` es `true`
/// (pestaña Terminal en modo desarrollador), incluye TODOS los procesos vivos de sesiones de
/// agentes, subagentes, cola de comandos e hijos directos de Cockpit sin recortar a 4/8.
pub fn active_terminal_processes_scoped(
    workspace: Option<&Path>,
    active_thread_id: Option<&str>,
    include_all_cockpit: bool,
) -> Vec<ActiveTerminalProcess> {
    let sys_guard = lock_and_refresh_proc_sys();
    let sys = &sys_guard.0;

    let self_pid = std::process::id();
    let now = chrono::Utc::now().timestamp();
    let active_tid = active_thread_id.map(str::trim).filter(|s| !s.is_empty());

    let mut parent_of: HashMap<u32, u32> = HashMap::new();
    for (pid, proc_) in sys.processes() {
        if let Some(parent) = proc_.parent() {
            parent_of.insert(pid.as_u32(), parent.as_u32());
        }
    }

    let is_descendant_of = |mut pid: u32, roots: &HashSet<u32>| -> bool {
        if roots.is_empty() {
            return false;
        }
        for _ in 0..16 {
            let Some(&parent) = parent_of.get(&pid) else {
                break;
            };
            if parent == 0 || parent == pid {
                break;
            }
            if roots.contains(&parent) {
                return true;
            }
            pid = parent;
        }
        false
    };

    let mut result: Vec<ActiveTerminalProcess> = Vec::new();
    let mut job_root_pids: HashSet<u32> = HashSet::new();

    for job in jobs() {
        if job.state != "Ejecutando" && job.state != "En espera" {
            continue;
        }
        if job_path(&job.id).with_extension("cancel").exists() {
            continue;
        }
        if job.state == "Ejecutando" {
            if let Some(pid) = job.pid {
                let alive = sys.process(Pid::from_u32(pid)).is_some();
                let age = now.saturating_sub(job.started_at.unwrap_or(job.submitted_at));
                if !alive && age > 3 {
                    continue;
                }
                job_root_pids.insert(pid);
            }
        }
        if !include_all_cockpit && job.thread_id.as_deref() != active_tid {
            continue;
        }
        if !include_all_cockpit
            && let Some(ws) = workspace
            && !path_within_workspace(&job.cwd, ws)
        {
            continue;
        }
        let first_line = job
            .command
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or(&job.command);
        let mut label: String = first_line.chars().take(72).collect();
        if first_line.chars().count() > 72 {
            label.push('…');
        }
        result.push(ActiveTerminalProcess {
            key: format!("job:{}", job.id),
            label,
            command: job.command.clone(),
            cwd: Some(job.cwd.clone()),
            thread_id: job.thread_id.clone(),
            started_at: job.started_at.unwrap_or(job.submitted_at),
            pid: job.pid,
            source: TerminalProcessSource::QueuedJob {
                job_id: job.id,
                queued: job.state == "En espera",
            },
        });
    }

    let agent_sessions: HashMap<u32, (String, PathBuf)> = crate::coordination::active_sessions()
        .into_iter()
        .filter(|s| {
            s.status == "Trabajando"
                && s.pid != 0
                && s.pid != self_pid
                && now.saturating_sub(s.heartbeat_at) <= 600
        })
        .map(|s| (s.pid, (s.thread_id, s.working_dir)))
        .collect();

    let find_ancestor_session = |mut pid: u32| -> Option<&(String, PathBuf)> {
        if agent_sessions.is_empty() {
            return None;
        }
        for _ in 0..16 {
            let Some(&parent) = parent_of.get(&pid) else {
                break;
            };
            if parent == 0 || parent == pid {
                break;
            }
            if let Some(sess) = agent_sessions.get(&parent) {
                return Some(sess);
            }
            pid = parent;
        }
        None
    };

    struct OsCandidate {
        pid: u32,
        exe_stem: String,
        label: String,
        command: String,
        cwd: Option<PathBuf>,
        thread_id: Option<String>,
        started_at: i64,
    }

    let mut self_roots: HashSet<u32> = HashSet::new();
    self_roots.insert(self_pid);
    let ws_norm_lower = workspace.map(|ws| {
        ws.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .trim_end_matches(['\\', '/'])
            .to_ascii_lowercase()
    });

    let mut candidates: Vec<OsCandidate> = Vec::new();
    for (pid_obj, proc_) in sys.processes() {
        let pid = pid_obj.as_u32();
        if pid == 0
            || pid == self_pid
            || job_root_pids.contains(&pid)
            || is_descendant_of(pid, &job_root_pids)
            || agent_sessions.contains_key(&pid)
        {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_string();
        let exe_stem = normalized_exe_stem(&name);
        let cmd_args: Vec<String> = proc_
            .cmd()
            .iter()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        let cmd_line = if cmd_args.is_empty() {
            name.clone()
        } else {
            cmd_args.join(" ")
        };
        let cmd_lower = cmd_line.to_ascii_lowercase();
        if is_excluded_process(&exe_stem, &cmd_lower) {
            continue;
        }

        let proc_cwd = proc_.cwd().map(Path::to_path_buf);
        let in_workspace = workspace.is_some_and(|ws| {
            proc_cwd
                .as_deref()
                .is_some_and(|c| path_within_workspace(c, ws))
        }) || ws_norm_lower
            .as_deref()
            .is_some_and(|ws_l| !ws_l.is_empty() && cmd_lower.contains(ws_l));

        let is_runner = is_workspace_script_runner(&exe_stem);
        let is_shell = is_shell_wrapper(&exe_stem);
        let shell_has_command = is_shell
            && cmd_args.len() > 1
            && !matches!(
                cmd_args.last().map(String::as_str),
                Some("-l" | "-i" | "--login" | "-NoLogo" | "-NoExit")
            );

        let (include, owner_tid) = if let Some((sess_tid, sess_dir)) = find_ancestor_session(pid) {
            let matches_owner = include_all_cockpit
                || if !sess_tid.is_empty() {
                    active_tid.is_some_and(|tid| tid == sess_tid)
                } else {
                    active_tid.is_none() && workspace.is_some_and(|ws| path_within_workspace(sess_dir, ws))
                };
            let is_run = is_runner || shell_has_command || (is_shell && !include_all_cockpit);
            (
                matches_owner && is_run,
                (!sess_tid.is_empty()).then(|| sess_tid.clone()),
            )
        } else if include_all_cockpit && is_descendant_of(pid, &self_roots) {
            (is_runner || shell_has_command, None)
        } else {
            (active_tid.is_none() && in_workspace && is_runner, None)
        };
        if !include {
            continue;
        }

        let started = proc_.start_time() as i64;
        candidates.push(OsCandidate {
            pid,
            exe_stem,
            label: compact_command_label(&name, &cmd_args),
            command: cmd_line,
            cwd: proc_cwd,
            thread_id: owner_tid,
            started_at: if started > 0 { started } else { now },
        });
    }

    let candidate_pids: HashSet<u32> = candidates.iter().map(|c| c.pid).collect();
    let mut shells_with_listed_child: HashSet<u32> = HashSet::new();
    for c in &candidates {
        let mut cur = c.pid;
        for _ in 0..8 {
            let Some(&parent) = parent_of.get(&cur) else {
                break;
            };
            if candidate_pids.contains(&parent) {
                shells_with_listed_child.insert(parent);
            }
            cur = parent;
        }
    }

    for c in candidates {
        if is_shell_wrapper(&c.exe_stem) && shells_with_listed_child.contains(&c.pid) {
            continue;
        }
        result.push(ActiveTerminalProcess {
            key: format!("pid:{}", c.pid),
            label: c.label,
            command: c.command,
            cwd: c.cwd,
            thread_id: c.thread_id,
            started_at: c.started_at,
            pid: Some(c.pid),
            source: TerminalProcessSource::OsProcess { pid: c.pid },
        });
    }

    result.sort_by_key(|p| {
        let rank = match p.source {
            TerminalProcessSource::QueuedJob { queued: false, .. } => 0,
            TerminalProcessSource::OsProcess { .. } => 1,
            TerminalProcessSource::QueuedJob { queued: true, .. } => 2,
        };
        (rank, p.started_at, p.key.clone())
    });
    result.truncate(if include_all_cockpit { 32 } else { 16 });
    result
}

/// Detiene un trabajo encolado o termina un proceso del sistema operativo.
pub fn stop_terminal_process(source: &TerminalProcessSource, owner: Option<&str>) -> Result<(), String> {
    match source {
        TerminalProcessSource::QueuedJob { job_id, .. } => super::cancel_for_thread(job_id, owner),
        TerminalProcessSource::OsProcess { pid } => kill_pid_tree(*pid),
    }
}
