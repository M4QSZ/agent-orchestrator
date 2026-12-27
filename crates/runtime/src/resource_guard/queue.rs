//! Cola FIFO de comandos en disco entre procesos, bloqueo de trabajos pesados y terminación de árboles PID.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};

use super::metrics::{MtimeFileCache, for_path, limits, persisted_snapshot, snapshot, start};

static QUEUE_WAKEUP: LazyLock<(Mutex<u64>, Condvar)> =
    LazyLock::new(|| (Mutex::new(0), Condvar::new()));
static QUEUE_BUSY: AtomicBool = AtomicBool::new(false);

pub(super) fn notify_queue_workers() {
    let (lock, cv) = &*QUEUE_WAKEUP;
    let mut seq = lock.lock().unwrap_or_else(|e| e.into_inner());
    *seq = seq.wrapping_add(1);
    cv.notify_all();
}

pub(super) fn queue_wakeup_seq() -> u64 {
    let (lock, _) = &*QUEUE_WAKEUP;
    *lock.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn wait_queue_wakeup(last_seq: u64, timeout: std::time::Duration) -> (u64, bool) {
    let (lock, cv) = &*QUEUE_WAKEUP;
    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if *guard != last_seq {
        return (*guard, true);
    }
    let (guard, _) = cv
        .wait_timeout_while(guard, timeout, |seq| *seq == last_seq)
        .unwrap_or_else(|e| e.into_inner());
    let woken = *guard != last_seq;
    (*guard, woken)
}

pub(super) fn set_queue_busy(busy: bool) {
    QUEUE_BUSY.store(busy, Ordering::Relaxed);
}

pub(super) fn has_active_work() -> bool {
    if QUEUE_BUSY.load(Ordering::Relaxed) {
        return true;
    }
    !ACTIVE_AGENT_PGIDS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty()
}

/// Trabajo de terminal encolado o ejecutado por el coordinador FIFO de Cockpit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueuedCommand {
    pub id: String,
    pub command: String,
    pub cwd: PathBuf,
    pub submitted_at: i64,
    /// Missing on legacy jobs and commands outside a chat. These stay exclusive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub started_at: Option<i64>,
    #[serde(default)]
    pub pid: Option<u32>,
    pub state: String,
    pub output: String,
    pub exit_code: Option<i32>,
    pub cancel: bool,
    pub timeout_secs: u64,
}

pub(super) fn job_path(id: &str) -> PathBuf {
    app_data_dir()
        .join("command_queue")
        .join(format!("{id}.json"))
}

fn write_job(job: &QueuedCommand) -> Result<(), String> {
    atomic_write_bytes(
        &job_path(&job.id),
        &serde_json::to_vec(job).map_err(|e| e.to_string())?,
    )
}

/// Lista todos los trabajos registrados en `command_queue/` ordenados por identificador.
pub fn jobs() -> Vec<QueuedCommand> {
    let root = app_data_dir();
    let mut jobs = std::fs::read_dir(root.join("command_queue"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|e| {
            read_job_in(&root, e.path().file_stem()?.to_str()?)
        })
        .collect::<Vec<_>>();
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    jobs
}

/// Limpia trabajos finalizados antiguos y archivos huérfanos `.out`/`.err`/`.cancel`.
pub fn prune_old_jobs(keep_finished: usize, max_age_secs: u64) -> usize {
    let dir = app_data_dir().join("command_queue");
    let now = chrono::Utc::now().timestamp();
    let all = jobs();
    let mut finished: Vec<QueuedCommand> = all
        .into_iter()
        .filter(|j| j.state != "Ejecutando" && j.state != "En espera")
        .collect();
    finished.sort_by(|a, b| b.submitted_at.cmp(&a.submitted_at));
    let mut removed = 0usize;
    let mut kept_ids = HashSet::<String>::new();
    for (idx, job) in finished.into_iter().enumerate() {
        let age = now.saturating_sub(job.submitted_at).max(0) as u64;
        if idx >= keep_finished || age > max_age_secs {
            let base = dir.join(format!("{}.json", job.id));
            if std::fs::remove_file(&base).is_ok() {
                removed += 1;
            }
            let _ = std::fs::remove_file(base.with_extension("out"));
            let _ = std::fs::remove_file(base.with_extension("err"));
            let _ = std::fs::remove_file(base.with_extension("cancel"));
        } else {
            kept_ids.insert(job.id);
        }
    }
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if matches!(ext, "out" | "err" | "cancel" | "lock") {
            let json_peer = path.with_extension("json");
            if !json_peer.exists() && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    let _ = kept_ids;
    removed
}

// Job identifiers are never paths, including when supplied by a model.
pub(crate) fn read_job(id: &str) -> Option<QueuedCommand> {
    read_job_in(&app_data_dir(), id)
}

fn read_job_in(root: &Path, id: &str) -> Option<QueuedCommand> {
    if id.is_empty() || id.len() > 100 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let path = root.join("command_queue").join(format!("{id}.json"));
    let load = || {
        let job: QueuedCommand = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
        (job.id == id).then_some(job)
    };
    let job = load()?;
    if job.state != "Ejecutando" {
        return Some(job);
    }
    // A different chat can hold the shared build lock long after this worker
    // has exited. Check the job's own lock through the final output write.
    // Older workers only have the global lock.
    let lock = if path.with_extension("lock").exists() {
        lock_in(root, &format!("command_queue/{id}.lock"), false)
    } else {
        try_lock_heavy_in(root)
    };
    let Ok(_permit) = lock else { return Some(job) };
    let mut job = load()?;
    if job.state != "Ejecutando" || job.pid.is_some_and(|pid| queue_child_alive(pid, job.started_at)) {
        return Some(job);
    }
    job.state = "Interrumpido".into();
    job.exit_code = None;
    for ext in ["out", "err"] {
        if let Ok(tail) = log_tail(&path.with_extension(ext)) {
            job.output.push_str(&tail);
        }
    }
    job.output.push_str("\nCockpit perdió la conexión con el proceso. Comprueba el resultado antes de volver a ejecutar el comando.");
    if let Err(error) = serde_json::to_vec(&job)
        .map_err(|e| e.to_string())
        .and_then(|bytes| atomic_write_bytes(&path, &bytes))
    {
        job.output.push_str(&format!("\nNo se pudo guardar el estado del comando ({error})."));
    }
    Some(job)
}

// Bound each stream even if another client left an oversized log on disk.
fn log_tail_limit(path: &Path, limit: u64) -> std::io::Result<String> {
    use std::io::{Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(limit);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes)?;
    let prefix = if start > 0 { "[…] " } else { "" };
    Ok(format!("{prefix}{}\n", String::from_utf8_lossy(&bytes)))
}

fn log_tail(path: &Path) -> std::io::Result<String> {
    log_tail_limit(path, 8192)
}

fn queue_child_alive(pid: u32, started_at: Option<i64>) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let pid = Pid::from_u32(pid);
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing(),
    );
    system.process(pid).is_some_and(|process| {
        // A newer process can reuse a PID after a worker crashes. Allow clock
        // granularity and startup time. Never send a signal to that process.
        started_at.is_none_or(|t| process.start_time() <= (t.max(0) as u64).saturating_add(60))
    })
}

/// The scheduler always scans all jobs. User-facing queries must select the
/// owner before taking a page or reading logs, even in a shared directory.
pub(crate) fn bridge_thread() -> Option<String> {
    std::env::var("COCKPIT_THREAD_ID").ok()
        .and_then(|s| orchestrator_core::AgentId::from_uuid_str(&s))
        .map(|id| id.to_string())
}

pub fn jobs_for_thread(thread: Option<&str>) -> Vec<QueuedCommand> {
    jobs().into_iter().filter(|j| j.thread_id.as_deref() == thread).collect()
}

pub(crate) fn bridge_jobs() -> Vec<QueuedCommand> {
    jobs_for_thread(bridge_thread().as_deref())
}

pub(crate) fn bridge_job(id: &str) -> Option<QueuedCommand> {
    read_job(id).filter(|j| j.thread_id == bridge_thread())
}

/// Devuelve el estado y las últimas líneas de salida de los trabajos del proyecto.
pub fn terminal_status(project: &Path, id: Option<&str>, lines: usize) -> serde_json::Value {
    terminal_status_for_thread(project, id, lines, bridge_thread().as_deref())
}

pub fn terminal_status_for_thread(
    project: &Path, id: Option<&str>, lines: usize, thread: Option<&str>,
) -> serde_json::Value {
    let project = project
        .canonicalize()
        .unwrap_or_else(|_| project.to_path_buf());
    let lines = lines.clamp(1, 80);
    let selected = match id {
        Some(id) => read_job(id).into_iter().collect(),
        None => jobs(),
    };
    let result = selected.into_iter()
        .rev()
        .filter(|job| job.thread_id.as_deref() == thread && job.cwd.starts_with(&project))
        .filter(|job| id.is_none_or(|id| job.id == id))
        .take(if id.is_some() { 1 } else { 5 })
        .map(|job| {
            let mut output = job.output;
            if job.state == "Ejecutando" {
                let stdout = job_path(&job.id).with_extension("out");
                let stderr = stdout.with_extension("err");
                output = format!(
                    "{}\n{}",
                    log_tail(&stdout).unwrap_or_default(),
                    log_tail(&stderr).unwrap_or_default()
                );
            }
            let tail = output
                .lines()
                .rev()
                .take(lines)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            let tail = tail
                .chars()
                .rev()
                .take(6000)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>();
            serde_json::json!({
                "id": job.id,
                "command": job.command,
                "state": job.state,
                "exit_code": job.exit_code,
                "tail": tail
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({ "jobs": result })
}

/// Encola un nuevo comando para ejecución serializada en `cwd`.
pub fn submit(command: &str, cwd: &Path, timeout: u64) -> Result<QueuedCommand, String> {
    submit_for_thread(command, cwd, timeout, bridge_thread().as_deref())
}

pub fn submit_for_thread(
    command: &str, cwd: &Path, timeout: u64, thread: Option<&str>,
) -> Result<QueuedCommand, String> {
    let thread_id = thread.map(|value| {
        orchestrator_core::AgentId::from_uuid_str(value)
            .map(|id| id.to_string()).ok_or("Identificador de chat inválido")
    }).transpose()?;
    if command.trim().is_empty() || command.len() > 32_768 {
        return Err("Comando vacío o demasiado largo.".into());
    }
    let cwd = cwd.canonicalize().map_err(|e| e.to_string())?;
    let now = chrono::Utc::now();
    let job = QueuedCommand {
        id: format!(
            "{:020}-{}",
            now.timestamp_nanos_opt().unwrap_or_default(),
            orchestrator_core::AgentId::new()
        ),
        command: command.into(),
        cwd,
        submitted_at: now.timestamp(),
        thread_id,
        started_at: None,
        pid: None,
        state: "En espera".into(),
        output: String::new(),
        exit_code: None,
        cancel: false,
        timeout_secs: timeout.clamp(5, 3600),
    };
    if let Some(submitted) = STDIO_JOBS.as_ref() {
        let mut local = submitted.lock().unwrap_or_else(|e| e.into_inner());
        write_job(&job)?;
        local.insert(job.id.clone());
    } else {
        write_job(&job)?;
    }
    set_queue_busy(true);
    start();
    notify_queue_workers();
    Ok(job)
}

/// Solicita la cancelación inmediata de un trabajo en espera o en ejecución.
pub fn cancel(id: &str) -> Result<(), String> {
    cancel_for_thread(id, bridge_thread().as_deref())
}

pub fn cancel_for_thread(id: &str, thread: Option<&str>) -> Result<(), String> {
    let mut job = read_job(id).filter(|job| job.thread_id.as_deref() == thread)
        .ok_or("Comando no encontrado")?;
    if !matches!(job.state.as_str(), "En espera" | "Ejecutando") {
        return Err("El comando ya terminó".into());
    }
    atomic_write_bytes(&job_path(&job.id).with_extension("cancel"), b"1")?;
    if job.state == "En espera" {
        job.state = "Cancelado".into();
        job.cancel = true;
        let _ = write_job(&job);
    }
    notify_queue_workers();
    Ok(())
}

/// Permiso exclusivo a nivel de máquina para operaciones pesadas (mantiene bloqueo de archivo SO).
pub struct HeavyPermit {
    _lock: std::fs::File,
}

impl Drop for HeavyPermit {
    fn drop(&mut self) {
        // Do not leave the lock held by a concurrently forked process until exec.
        let _ = self._lock.unlock();
    }
}

/// Motivo por el cual no se pudo adquirir `heavy-work.lock`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermitDenied {
    /// Otro proceso pesado mantiene actualmente `heavy-work.lock`.
    LockBusy,
    /// Los recursos del equipo (CPU, RAM o disco) superan los límites o aún no hay muestra válida.
    ResourcePressure(String),
    /// Error de E/S al abrir o bloquear `heavy-work.lock`.
    Io(String),
}

fn freshest_snapshot() -> super::metrics::Resources {
    let mem = snapshot();
    let disk = persisted_snapshot();
    if mem.sampled_at >= disk.sampled_at {
        mem
    } else {
        disk
    }
}

const PARALLEL_FILE: &str = "parallel-chats.json";
static PARALLEL_CACHE: OnceLock<Mutex<MtimeFileCache<bool>>> = OnceLock::new();

pub fn parallel_chats() -> bool {
    let path = app_data_dir().join(PARALLEL_FILE);
    let cache = PARALLEL_CACHE.get_or_init(|| Mutex::new(MtimeFileCache::new()));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_load(&path, |b| b == b"true", || false)
}

pub fn set_parallel_chats(enabled: bool) -> Result<(), String> {
    let root = app_data_dir();
    let _claim = lock_in(&root, "queue-claim.lock", false)
        .map_err(|_| "Cola ocupada. Inténtalo de nuevo.".to_owned())?;
    let path = root.join(PARALLEL_FILE);
    atomic_write_bytes(&path, if enabled { b"true" } else { b"false" })?;
    let cache = PARALLEL_CACHE.get_or_init(|| Mutex::new(MtimeFileCache::new()));
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .store_known(&path, enabled);
    if enabled {
        super::metrics::ensure_parallel_lane_worker();
    }
    notify_queue_workers();
    Ok(())
}

pub(super) fn try_lock_heavy_in(dir: &Path) -> Result<HeavyPermit, PermitDenied> {
    lock_in(dir, "heavy-work.lock", false)
}

fn lock_in(dir: &Path, name: &str, shared: bool) -> Result<HeavyPermit, PermitDenied> {
    std::fs::create_dir_all(dir).map_err(|e| PermitDenied::Io(e.to_string()))?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(name))
        .map_err(|e| PermitDenied::Io(e.to_string()))?;
    match if shared { file.try_lock_shared() } else { file.try_lock() } {
        Ok(()) => Ok(HeavyPermit { _lock: file }),
        Err(std::fs::TryLockError::WouldBlock) => Err(PermitDenied::LockBusy),
        Err(std::fs::TryLockError::Error(e)) => Err(PermitDenied::Io(e.to_string())),
    }
}

/// Intenta adquirir `heavy-work.lock` devolviendo el motivo exacto si no está disponible.
pub fn try_permit_detailed(cwd: &Path) -> Result<HeavyPermit, PermitDenied> {
    let resources = for_path(freshest_snapshot(), cwd);
    if resources.heavy_blocked(&limits()) {
        return Err(PermitDenied::ResourcePressure(resources.label()));
    }
    try_lock_heavy_in(&app_data_dir())
}

/// Intenta adquirir el permiso exclusivo `heavy-work.lock` si el equipo tiene recursos disponibles.
pub fn try_permit(cwd: &Path) -> Option<HeavyPermit> {
    try_permit_detailed(cwd).ok()
}

/// Espera hasta `max_wait` (sondeando cada `poll_interval`) a que `heavy-work.lock` y los recursos queden libres.
pub(super) fn wait_permit_with<F>(
    max_wait: std::time::Duration,
    poll_interval: std::time::Duration,
    mut attempt: F,
) -> Result<HeavyPermit, PermitDenied>
where
    F: FnMut() -> Result<HeavyPermit, PermitDenied>,
{
    let deadline = std::time::Instant::now() + max_wait;
    loop {
        match attempt() {
            Ok(permit) => return Ok(permit),
            Err(err @ PermitDenied::Io(_)) => return Err(err),
            Err(err) => {
                let now = std::time::Instant::now();
                if now >= deadline {
                    return Err(err);
                }
                std::thread::sleep(poll_interval.min(deadline - now));
            }
        }
    }
}

/// Espera hasta `max_wait` a que `heavy-work.lock` y los recursos del sistema permitan ejecutar un trabajo pesado.
pub fn wait_permit(cwd: &Path, max_wait: std::time::Duration) -> Result<HeavyPermit, PermitDenied> {
    wait_permit_with(max_wait, std::time::Duration::from_millis(500), || {
        try_permit_detailed(cwd)
    })
}

fn drain(mut pipe: impl Read, path: PathBuf) {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        // One writer per stream. Windows append-only handles cannot truncate the log.
        .write(true)
        .truncate(true)
        .read(true)
        .open(path)
        .ok();
    let mut count = 0usize;
    let mut buffer = [0; 4096];
    while let Ok(n) = pipe.read(&mut buffer) {
        if n == 0 {
            break;
        }
        if let Some(file) = &mut file {
            // Roll the bounded log forward so the end of a verbose build stays visible.
            if count + n > 262_144 {
                use std::io::{Seek, SeekFrom};
                let mut tail = Vec::with_capacity(131_072);
                if file.seek(SeekFrom::End(-131_072)).is_ok()
                    && file.read_to_end(&mut tail).is_ok()
                    && file.rewind().is_ok()
                    && file.set_len(0).is_ok()
                {
                    let _ = file.write_all(&tail);
                    count = tail.len();
                } else {
                    continue;
                }
            }
            if file.write_all(&buffer[..n]).is_ok() { count += n; }
        }
    }
}

fn prepare_job_path(cmd: &mut Command, inherited: Option<&std::ffi::OsStr>) {
    // A GUI worker can have only the system PATH, even when the submitting
    // terminal has cargo or node. Append the same tool paths as direct runs.
    let program = cmd.get_program().to_string_lossy();
    if let Some(path) = crate::agent_runner::augment_child_path(inherited, &program) {
        cmd.env("PATH", path);
    }
}

// A short-lived stdio bridge exits with its client. It may advance the FIFO
// while waiting for its own requests, but must not pick up the next client's
// work after reporting its last result. The desktop worker is long-lived.
static STDIO_JOBS: std::sync::LazyLock<Option<std::sync::Mutex<HashSet<String>>>> =
    std::sync::LazyLock::new(|| {
        std::env::args_os()
            .any(|a| a == "--mcp-bridge")
            .then(Default::default)
    });

fn next_pending(
    local: Option<&std::sync::Mutex<HashSet<String>>>,
    parallel: bool,
    read: impl FnOnce() -> Vec<QueuedCommand>,
) -> Option<QueuedCommand> {
    let mut owned = local.map(|ids| ids.lock().unwrap_or_else(|e| e.into_inner()));
    if owned.as_ref().is_some_and(|ids| ids.is_empty()) {
        return None;
    }
    let queue = read();
    if let Some(ids) = owned.as_mut() {
        ids.retain(|id| queue.iter().any(|j| j.id == *id && j.state == "En espera"));
        if ids.is_empty() {
            return None;
        }
    }
    select_waiting(&queue, parallel, owned.as_deref())
}

// A single short claim lock protects selection and the transition to Running
// across desktop workers and MCP processes. The heavy-work lock below is held
// through the final result. Legacy heavy work always takes it exclusively.
fn select_waiting(queue: &[QueuedCommand], parallel: bool, owned: Option<&HashSet<String>>) -> Option<QueuedCommand> {
    let active: Vec<_> = queue.iter().filter(|j| j.state == "Ejecutando").collect();
    if active.len() >= 2 || !active.is_empty() && (!parallel || active[0].thread_id.is_none()) {
        return None;
    }
    for job in queue.iter().filter(|j| j.state == "En espera") {
        if !active.is_empty() {
            // Unattributed commands are an exclusive barrier. Older messages of the
            // currently running chat remain queued in their original order.
            job.thread_id.as_ref()?;
            if job.thread_id == active[0].thread_id { continue }
            // Different chats may still write to the same project. Avoid overlapping builds.
            let left = &job.cwd;
            let right = &active[0].cwd;
            if left.starts_with(right) || right.starts_with(left) { continue }
        }
        if parallel && owned.is_some_and(|ids| !ids.contains(&job.id)) {
            return None;
        }
        return Some(job.clone());
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QueueStep {
    /// A job ran, was cancelled, or contention/resource gates should be retried soon.
    Ran,
    /// No job can run right now, but at least one job is still `Ejecutando` or `En espera`
    /// (e.g. held by another process whose crash releases its file lock without changing dir mtime).
    Blocked,
    /// No `Ejecutando` or `En espera` jobs exist in `command_queue/`.
    Idle,
}

fn has_live_queue_jobs() -> bool {
    jobs().into_iter().any(|j| j.state == "Ejecutando" || j.state == "En espera")
}

#[allow(dead_code)]
pub(super) fn run_next() -> Result<bool, String> {
    run_next_step().map(|step| matches!(step, QueueStep::Ran))
}

pub(super) fn run_next_step() -> Result<QueueStep, String> {
    let root = app_data_dir();
    let Ok(claim) = lock_in(&root, "queue-claim.lock", false) else {
        return Ok(QueueStep::Ran);
    };
    let Some(mut job) = next_pending(STDIO_JOBS.as_ref(), parallel_chats(), jobs) else {
        return Ok(if has_live_queue_jobs() {
            QueueStep::Blocked
        } else {
            QueueStep::Idle
        });
    };
    let resources = for_path(freshest_snapshot(), &job.cwd);
    if resources.heavy_blocked(&limits()) {
        return Ok(QueueStep::Ran);
    }
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let slots = resources.build_slots(cores);
    let parallel = parallel_chats() && job.thread_id.is_some() && slots >= 2;
    let Ok(_permit) = lock_in(&root, "heavy-work.lock", parallel) else {
        return Ok(QueueStep::Ran);
    };
    // Independent OS locks also cap concurrency if a status file cannot be read.
    let _lane = if parallel {
        let Ok(lane) = lock_in(&root, "queue-0.lock", false)
            .or_else(|_| lock_in(&root, "queue-1.lock", false))
        else {
            return Ok(QueueStep::Ran);
        };
        Some(lane)
    } else {
        None
    };
    job = serde_json::from_slice(&std::fs::read(job_path(&job.id)).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if job.state != "En espera" || job.cancel {
        return Ok(QueueStep::Ran);
    }
    if job_path(&job.id).with_extension("cancel").exists() {
        job.state = "Cancelado".into();
        write_job(&job)?;
        return Ok(QueueStep::Ran);
    }
    let owner = lock_in(&root, &format!("command_queue/{}.lock", job.id), false)
        .map_err(|e| format!("No se pudo reservar el trabajo {}: {e:?}", job.id))?;
    job.state = "Ejecutando".into();
    job.started_at = Some(chrono::Utc::now().timestamp());
    write_job(&job)?;
    drop(claim);
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &job.command]);
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", &job.command]);
        c
    };
    prepare_job_path(&mut cmd, std::env::var_os("PATH").as_deref());
    // Preserve explicit user settings and command-line flags.
    let slots = if parallel { slots / 2 } else { slots }.max(1).to_string();
    if let Some(id) = &job.thread_id {
        cmd.env("COCKPIT_THREAD_ID", id);
    } else {
        cmd.env_remove("COCKPIT_THREAD_ID");
    }
    for key in ["CARGO_BUILD_JOBS", "CMAKE_BUILD_PARALLEL_LEVEL"] {
        if std::env::var_os(key).is_none() {
            cmd.env(key, &slots);
        }
    }
    let result = (|| {
        let mut child = cmd
            .current_dir(&job.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        job.pid = Some(child.id());
        let _ = write_job(&job);
        let out = app_data_dir()
            .join("command_queue")
            .join(format!("{}.out", job.id));
        let err = out.with_extension("err");
        let output_path = out.clone();
        let error_path = err.clone();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let reader = std::thread::spawn(move || drain(stdout, output_path));
        let errors = std::thread::spawn(move || drain(stderr, error_path));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(job.timeout_secs);
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                job.exit_code = status.code();
                job.state = if status.success() { "Listo" } else { "Error" }.into();
                break;
            }
            let cancel = job_path(&job.id).with_extension("cancel").exists();
            if cancel || std::time::Instant::now() > deadline {
                kill_process_tree(&mut child);
                job.state = if cancel {
                    "Cancelado"
                } else {
                    "Tiempo agotado"
                }
                .into();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let _ = reader.join();
        let _ = errors.join();
        const FINISHED_STREAM_TAIL_BYTES: u64 = 16_384;
        job.output = format!(
            "{}\n{}",
            log_tail_limit(&out, FINISHED_STREAM_TAIL_BYTES).unwrap_or_default(),
            log_tail_limit(&err, FINISHED_STREAM_TAIL_BYTES).unwrap_or_default()
        );
        Ok::<_, String>(())
    })();
    if let Err(e) = result {
        job.state = "Error".into();
        job.output = e;
    }
    write_job(&job)?;
    let base = job_path(&job.id);
    drop(owner);
    let _ = std::fs::remove_file(base.with_extension("lock"));
    let _ = std::fs::remove_file(base.with_extension("out"));
    let _ = std::fs::remove_file(base.with_extension("err"));
    let _ = std::fs::remove_file(base.with_extension("cancel"));
    Ok(QueueStep::Ran)
}

#[cfg(not(windows))]
fn collect_unix_descendants(root_pid: u32) -> Vec<u32> {
    let mut visited = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    let mut out = Vec::new();
    visited.insert(root_pid);
    queue.push_back(root_pid);
    while let Some(parent) = queue.pop_front() {
        let Ok(res) = Command::new("pgrep")
            .args(["-P", &parent.to_string()])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            continue;
        };
        if !res.status.success() {
            continue;
        }
        let txt = String::from_utf8_lossy(&res.stdout);
        for tok in txt.split_whitespace() {
            if let Ok(child_pid) = tok.parse::<u32>()
                && child_pid > 1
                && child_pid != std::process::id()
                && visited.insert(child_pid)
            {
                out.push(child_pid);
                queue.push_back(child_pid);
            }
        }
    }
    out
}

#[cfg(any(not(windows), test))]
fn unix_kill_args<'a>(sig: &'a str, target: &'a str) -> [&'a str; 3] {
    // `--` es obligatorio antes de targets negativos (`-<pgid>`): sin él, `procps` 3.3.17
    // (Ubuntu 22.04) interpreta `-1xxxx` como `-1` y envía SIGTERM a todos los procesos del usuario.
    [sig, "--", target]
}

#[cfg(not(windows))]
fn unix_pid_or_pgid_alive(target: &str) -> bool {
    Command::new("kill")
        .args(unix_kill_args("-0", target))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(not(windows))]
fn unix_signal(sig: &str, target: &str) -> bool {
    Command::new("kill")
        .args(unix_kill_args(sig, target))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Termina un PID y todo su árbol de procesos descendientes (Windows/Linux/macOS),
/// incluyendo nietos (p.ej. `npm exec` -> `node`, `uvx` -> `python`) y el grupo `-PGID`.
pub fn kill_pid_tree(pid: u32) -> Result<(), String> {
    if pid <= 1 || pid == std::process::id() {
        return Err("PID inválido o protegido.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let pid_s = pid.to_string();
        let mut tk = Command::new("taskkill");
        tk.args(["/F", "/T", "/PID", &pid_s])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000);
        let status = tk.status().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("taskkill terminó con código {:?}", status.code()))
        }
    }
    #[cfg(not(windows))]
    {
        let pid_s = pid.to_string();
        let pgid_s = format!("-{pid}");
        let descendants = collect_unix_descendants(pid);
        for d in descendants.iter().rev() {
            let _ = unix_signal("-TERM", &d.to_string());
        }
        let _ = unix_signal("-TERM", &pgid_s);
        let root_ok = unix_signal("-TERM", &pid_s);

        let mut any_alive = false;
        for _ in 0..4 {
            let root_alive = unix_pid_or_pgid_alive(&pid_s);
            let pgid_alive = unix_pid_or_pgid_alive(&pgid_s);
            let desc_alive = descendants
                .iter()
                .any(|d| unix_pid_or_pgid_alive(&d.to_string()));
            any_alive = root_alive || pgid_alive || desc_alive;
            if !any_alive {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(35));
        }

        if any_alive {
            // Re-scan once more in case a dying parent spawned a last-second child.
            let extra = collect_unix_descendants(pid);
            for d in extra.iter().chain(descendants.iter()).rev() {
                let _ = unix_signal("-KILL", &d.to_string());
            }
            let _ = unix_signal("-KILL", &pgid_s);
            let _ = unix_signal("-KILL", &pid_s);
        }

        if root_ok || !unix_pid_or_pgid_alive(&pid_s) {
            Ok(())
        } else {
            Err(format!("kill no pudo terminar PID {pid}"))
        }
    }
}

/// Termina un proceso hijo y todos sus descendientes.
pub(crate) fn kill_process_tree(child: &mut std::process::Child) {
    let _ = kill_pid_tree(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

static ACTIVE_AGENT_PGIDS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashSet<u32>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TrackedAgentPgid {
    cockpit_pid: u32,
    agent_pgid: u32,
}

fn active_pgids_file_path() -> PathBuf {
    crate::skills::app_data_dir().join("active_agent_pgids.json")
}

fn persist_tracked_pgids_for_self(pgids: &std::collections::HashSet<u32>) {
    let path = active_pgids_file_path();
    let my_pid = std::process::id();
    let mut entries: Vec<TrackedAgentPgid> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    entries.retain(|e| e.cockpit_pid != my_pid);
    for &pgid in pgids {
        entries.push(TrackedAgentPgid {
            cockpit_pid: my_pid,
            agent_pgid: pgid,
        });
    }
    if entries.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    if let Ok(json) = serde_json::to_string(&entries) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Registra un PGID de agente hijo lanzado por Cockpit para garantizar su limpieza al salir.
pub fn register_active_agent_pgid(pgid: u32) {
    if pgid == 0 || pgid == std::process::id() {
        return;
    }
    let mut guard = ACTIVE_AGENT_PGIDS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.insert(pgid) {
        persist_tracked_pgids_for_self(&guard);
    }
}

/// Elimina y termina por completo (árbol + `-PGID`) un grupo de procesos de agente activo.
pub fn reap_agent_pgid(pgid: u32) {
    if pgid == 0 || pgid == std::process::id() {
        return;
    }
    let _ = kill_pid_tree(pgid);
    let mut guard = ACTIVE_AGENT_PGIDS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.remove(&pgid) {
        persist_tracked_pgids_for_self(&guard);
    }
}

/// Termina todos los grupos de procesos de agentes lanzados por esta instancia de Cockpit
/// (usado en `on_app_quit` / `on_window_should_close` para evitar MCPs huérfanos en RAM).
pub fn reap_all_active_agent_groups() {
    let pgids: Vec<u32> = {
        let mut guard = ACTIVE_AGENT_PGIDS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let drained: Vec<u32> = guard.drain().collect();
        persist_tracked_pgids_for_self(&guard);
        drained
    };
    if pgids.is_empty() {
        return;
    }
    let handles: Vec<_> = pgids
        .into_iter()
        .filter_map(|pgid| {
            std::thread::Builder::new()
                .name(format!("cockpit-reap-{pgid}"))
                .spawn(move || {
                    let _ = kill_pid_tree(pgid);
                })
                .ok()
        })
        .collect();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(600);
    for handle in handles {
        while !handle.is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
    }
}

/// Al arrancar Cockpit, limpia únicamente los PGIDs de agentes que quedaron huérfanos de
/// instancias anteriores de Cockpit que ya no están vivas (crash / `SIGKILL`).
pub fn reap_orphaned_agent_groups_from_dead_cockpit() {
    let path = active_pgids_file_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(entries) = serde_json::from_str::<Vec<TrackedAgentPgid>>(&raw) else {
        let _ = std::fs::remove_file(&path);
        return;
    };
    let my_pid = std::process::id();
    let mut survivors = Vec::new();
    for entry in entries {
        if entry.cockpit_pid == my_pid {
            survivors.push(entry);
            continue;
        }
        #[cfg(not(windows))]
        let owner_alive = unix_pid_or_pgid_alive(&entry.cockpit_pid.to_string());
        #[cfg(windows)]
        let owner_alive = false;
        if owner_alive {
            survivors.push(entry);
        } else if entry.agent_pgid > 1 && entry.agent_pgid != my_pid {
            let _ = kill_pid_tree(entry.agent_pgid);
        }
    }
    if survivors.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else if let Ok(json) = serde_json::to_string(&survivors) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Guarda RAII que registra el PGID al lanzar un agente y garantiza su reapado completo al caer.
pub struct ActiveAgentPgidGuard {
    pgid: u32,
}

impl ActiveAgentPgidGuard {
    pub fn new(pgid: u32) -> Self {
        register_active_agent_pgid(pgid);
        Self { pgid }
    }
}

impl Drop for ActiveAgentPgidGuard {
    fn drop(&mut self) {
        if self.pgid != 0 {
            reap_agent_pgid(self.pgid);
        }
    }
}

#[cfg(test)]
mod output_tests {
    #[test]
    fn same_folder_is_not_the_same_chat() {
        use super::*;
        let root = app_data_dir();
        std::fs::create_dir_all(&root).unwrap();
        for (id, owner) in [("a", Some("alpha")), ("b", Some("beta")), ("old", None)] {
            write_job(&QueuedCommand {
                id: id.into(), thread_id: owner.map(str::to_string), state: "En espera".into(),
                cwd: root.canonicalize().unwrap(), submitted_at: 0, started_at: None, pid: None,
                command: format!("echo {id}"), output: format!("out-{id}"), exit_code: None,
                cancel: false, timeout_secs: 10,
            }).unwrap();
        }
        for (id, owner) in [("a", Some("alpha")), ("b", Some("beta")), ("old", None)] {
            assert_eq!(jobs_for_thread(owner).len(), 1);
            let view = terminal_status_for_thread(&root, None, 10, owner);
            assert_eq!(view["jobs"][0]["id"], id);
            assert_eq!(view["jobs"].as_array().unwrap().len(), 1);
        }
        let empty = terminal_status_for_thread(&root, Some("b"), 10, Some("alpha"));
        assert_eq!(empty["jobs"].as_array().unwrap().len(), 0);
        assert!(cancel_for_thread("b", Some("alpha")).is_err());
        assert!(cancel_for_thread("old", Some("alpha")).is_err());
        assert!(!job_path("b").with_extension("cancel").exists());
        cancel_for_thread("b", Some("beta")).unwrap();
        assert_eq!(read_job("b").unwrap().state, "Cancelado");
        assert_eq!(read_job("a").unwrap().state, "En espera");
    }

    #[test]
    fn parallel_is_opt_in_ordered_and_bounded() {
        let f = |id: &str, chat: Option<&str>, state: &str| super::QueuedCommand {
            id: id.into(), thread_id: chat.map(str::to_owned), state: state.into(),
            cwd: std::path::PathBuf::from(chat.unwrap_or("unknown")), submitted_at: 0, started_at: None, pid: None,
            command: String::new(), output: String::new(), exit_code: None,
            cancel: false, timeout_secs: 10,
        };
        let mut queue = vec![
            f("1",Some("a"),"Ejecutando"), f("2",Some("a"),"En espera"),
            f("3",Some("b"),"En espera"), f("4",Some("c"),"En espera")
        ];
        let next = |q: &[super::QueuedCommand], on| super::select_waiting(q,on,None).map(|j|j.id);
        assert_eq!(next(&queue,false),None);
        assert_eq!(next(&queue,true).as_deref(),Some("3"));
        queue[2].cwd = "a/subproject".into();
        assert_eq!(next(&queue,true).as_deref(),Some("4"));
        queue[2].cwd = "b".into();
        queue[2].state="Ejecutando".into();
        assert_eq!(next(&queue,true),None);
        queue[0].state="Listo".into();
        assert_eq!(next(&queue,true).as_deref(),Some("2"));
        queue[1].thread_id=None;
        assert_eq!(next(&queue,true),None);
        queue[2].state="Listo".into();
        assert_eq!(next(&queue,false).as_deref(),Some("2"));
        let root=tempfile::tempdir().unwrap();
        let a=super::lock_in(root.path(),"heavy-work.lock",true).unwrap();
        let b=super::lock_in(root.path(),"heavy-work.lock",true).unwrap();
        drop(a);
        assert!(super::try_lock_heavy_in(root.path()).is_err());
        drop(b);
        assert!(super::try_lock_heavy_in(root.path()).is_ok());
    }

    #[test]
    fn stdio_worker_stops_before_claiming_the_next_clients_job() {
        let job = |id: &str, state: &str| super::QueuedCommand {
            id: id.into(), command: String::new(), cwd: Default::default(),
            thread_id: None, submitted_at: 0, started_at: None, pid: None, state: state.into(),
            output: String::new(), exit_code: None, cancel: false, timeout_secs: 60,
        };
        let owned = std::sync::Mutex::new(super::HashSet::from(["mine".to_owned()]));
        assert!(super::next_pending(Some(&owned), true, || {
            vec![job("older", "En espera"), job("mine", "En espera")]
        }).is_none());
        let first = super::next_pending(Some(&owned), false, || {
            vec![job("older", "En espera"), job("mine", "En espera")]
        });
        assert_eq!(first.unwrap().id, "older");
        let queue = || vec![job("mine", "Listo"), job("later", "En espera")];
        assert!(super::next_pending(Some(&owned), false, queue).is_none());
        assert!(super::next_pending(Some(&owned), false, || panic!("empty scope")).is_none());
        assert_eq!(super::next_pending(None, false, queue).unwrap().id, "later");
    }

    #[test]
    fn interrupted_jobs_keep_logs_and_never_replace_a_live_result() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("command_queue");
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test-id.json");
        let mut job = super::QueuedCommand {
            id: "test-id".into(), command: "fixture".into(), cwd: dir.clone(),
            thread_id: None, submitted_at: 1, started_at: Some(2), pid: None,
            state: "Ejecutando".into(), output: String::new(), exit_code: None,
            cancel: false, timeout_secs: 60,
        };
        let save = |job: &super::QueuedCommand| {
            std::fs::write(&path, serde_json::to_vec(job).unwrap()).unwrap();
        };
        let read = || super::read_job_in(root.path(), "test-id").unwrap();
        save(&job);
        std::fs::write(path.with_extension("out"), format!("{}started", "x".repeat(24_000))).unwrap();
        std::fs::write(path.with_extension("err"), "diagnostic").unwrap();
        let permit = super::try_lock_heavy_in(root.path()).unwrap();
        // A concurrent fork can retain the same open file description until exec.
        #[cfg(unix)]
        let _inherited = permit._lock.try_clone().unwrap();
        assert_eq!(read().state, "Ejecutando");
        drop(permit);
        job.pid = Some(std::process::id());
        job.started_at = Some(chrono::Utc::now().timestamp());
        save(&job);
        assert_eq!(read().state, "Ejecutando");
        job.pid = Some(i32::MAX as u32);
        save(&job);
        // An unrelated parallel build must not keep a dead worker in the FIFO.
        let _other = super::lock_in(root.path(), "heavy-work.lock", true).unwrap();
        let owner = super::lock_in(&dir, "test-id.lock", false).unwrap();
        assert_eq!(read().state, "Ejecutando");
        drop(owner);
        let recovered = read();
        assert_eq!(recovered.state, "Interrumpido");
        assert!(recovered.output.starts_with("[…] ") && recovered.output.len() < 9_000);
        assert_eq!(recovered.exit_code, None);
        assert!(recovered.output.contains("started") && recovered.output.contains("diagnostic"));
        assert_eq!(read().output, recovered.output);
        let persisted: super::QueuedCommand = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(persisted.state, "Interrumpido");
        job.state = "Listo".into();
        job.exit_code = Some(0);
        save(&job);
        assert_eq!(read().exit_code, Some(0));
        assert!(super::read_job_in(root.path(), "../test-id").is_none());
    }

    #[test]
    fn gui_queue_keeps_the_original_path_and_locates_sibling_tools() {
        let root = tempfile::tempdir().unwrap();
        let tools = root.path().join("tool bin");
        std::fs::create_dir(&tools).unwrap();
        let mut cmd = std::process::Command::new(tools.join("shell"));
        let original = std::env::join_paths([root.path()]).unwrap();
        super::prepare_job_path(&mut cmd, Some(&original));
        let (_, value) = cmd.get_envs().find(|(k, _)| *k == "PATH").unwrap();
        let dirs: Vec<_> = std::env::split_paths(value.unwrap()).collect();
        assert_eq!(dirs[0], root.path());
        assert_eq!(dirs.iter().filter(|dir| **dir == tools).count(), 1);
        #[cfg(unix)]
        if let Some(home) = std::env::var_os("HOME") {
            let cargo = std::path::PathBuf::from(home).join(".cargo/bin");
            assert!(!cargo.is_dir() || dirs.contains(&cargo));
        }
    }

    #[test]
    fn large_logs_keep_the_last_lines_and_reject_paths() {
        let path = std::env::temp_dir().join(crate::mesh_crypto::generate_nonce().1);
        let mut input = vec![b'x'; 750_000];
        input.extend_from_slice(b"\nDONE\n");
        super::drain(input.as_slice(), path.clone());
        let output = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.len() <= 262_144);
        assert!(output.ends_with(b"DONE\n"));
        assert!(super::read_job("../bad").is_none());
    }

    #[test]
    fn parallel_chats_cache_updates_on_write_and_condvar_wakes_workers() {
        let prev = super::parallel_chats();
        super::set_parallel_chats(true).unwrap();
        assert!(super::parallel_chats());
        super::set_parallel_chats(false).unwrap();
        assert!(!super::parallel_chats());
        let _ = super::set_parallel_chats(prev);

        let seq = super::queue_wakeup_seq();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(25));
            super::notify_queue_workers();
        });
        let started = std::time::Instant::now();
        let (next_seq, woken) =
            super::wait_queue_wakeup(seq, std::time::Duration::from_secs(2));
        handle.join().unwrap();
        assert!(woken);
        assert_ne!(next_seq, seq);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn unix_kill_args_separates_negative_pgid_and_blocks_pid_one() {
        assert_eq!(
            super::unix_kill_args("-TERM", "-12345"),
            ["-TERM", "--", "-12345"]
        );
        assert_eq!(
            super::unix_kill_args("-0", "-12345"),
            ["-0", "--", "-12345"]
        );
        assert!(super::kill_pid_tree(0).is_err());
        assert!(super::kill_pid_tree(1).is_err());
        assert!(super::kill_pid_tree(std::process::id()).is_err());
    }
}
