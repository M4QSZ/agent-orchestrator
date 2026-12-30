//! Ciclo de vida de sesiones activas (`active_sessions/*.json`), heartbeats y detección de conflictos.
// cockpit-size: Active session lifecycle, debounced disk flusher, cross-process touch cache, and conflict detection share LIVE_SESSIONS state.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex, Once};
use std::time::{Duration, Instant};

use orchestrator_core::{AgentEvent, AgentLaunchSpec};

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};

use super::ActiveSession;
use super::leases::release_all_locks_for_thread;

const SESSION_FLUSH_DEBOUNCE: Duration = Duration::from_millis(250);
const MAX_SESSION_PROMPT_BYTES: usize = 16 * 1024;
const MAX_SESSION_THINKING_BYTES: usize = 8 * 1024;
const MAX_SESSION_RESPONSE_BYTES: usize = 32 * 1024;
const MAX_SESSION_ACTIVITY_ITEMS: usize = 40;

fn append_capped_utf8(target: &mut String, delta: &str, max_bytes: usize, suffix: &str) {
    if delta.is_empty() || target.len() >= max_bytes {
        return;
    }
    let remaining = max_bytes.saturating_sub(target.len());
    if delta.len() <= remaining {
        target.push_str(delta);
    } else {
        let mut cut = remaining;
        while cut > 0 && !delta.is_char_boundary(cut) {
            cut -= 1;
        }
        target.push_str(&delta[..cut]);
        if !suffix.is_empty() {
            target.push_str(suffix);
        }
    }
}

fn clip_utf8_bytes(raw: &str, max_bytes: usize) -> String {
    if raw.len() <= max_bytes {
        return raw.to_string();
    }
    let mut cut = max_bytes;
    while cut > 0 && !raw.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…", &raw[..cut])
}

struct LiveSessionEntry {
    session: ActiveSession,
    dirty: bool,
    last_flushed: Instant,
}

static LIVE_SESSIONS: LazyLock<Mutex<HashMap<String, LiveSessionEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static FLUSHER_SIGNAL: LazyLock<(Mutex<bool>, Condvar)> =
    LazyLock::new(|| (Mutex::new(false), Condvar::new()));
static FLUSHER_STARTED: Once = Once::new();

fn ensure_flusher_started() {
    FLUSHER_STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("cockpit-session-flusher".into())
            .spawn(session_flusher_loop);
    });
}

fn notify_flusher() {
    ensure_flusher_started();
    let (lock, cvar) = &*FLUSHER_SIGNAL;
    if let Ok(mut pending) = lock.lock() {
        *pending = true;
        cvar.notify_one();
    }
}

fn session_flusher_loop() {
    let (lock, cvar) = &*FLUSHER_SIGNAL;
    loop {
        let wait_for = next_dirty_flush_delay(SESSION_FLUSH_DEBOUNCE);
        match wait_for {
            None => {
                // Zero idle CPU when no live session has dirty state.
                let Ok(mut pending) = lock.lock() else {
                    return;
                };
                while !*pending {
                    pending = match cvar.wait(pending) {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                }
                *pending = false;
            }
            Some(delay) if !delay.is_zero() => {
                let Ok(mut pending) = lock.lock() else {
                    return;
                };
                *pending = false;
                let _ = cvar.wait_timeout(pending, delay);
            }
            Some(_) => {
                flush_dirty_sessions_with_min_age(SESSION_FLUSH_DEBOUNCE);
            }
        }
    }
}

fn next_dirty_flush_delay(debounce: Duration) -> Option<Duration> {
    let map = LIVE_SESSIONS.lock().ok()?;
    let mut min_wait: Option<Duration> = None;
    for entry in map.values() {
        if !entry.dirty {
            continue;
        }
        let rem = debounce.saturating_sub(entry.last_flushed.elapsed());
        min_wait = Some(match min_wait {
            Some(cur) => cur.min(rem),
            None => rem,
        });
    }
    min_wait
}

/// Flushes all in-memory dirty sessions whose last flush was at least `min_age` ago.
/// Returns the number of session files written to disk.
fn flush_dirty_sessions_with_min_age(min_age: Duration) -> usize {
    let to_write: Vec<ActiveSession> = {
        let Ok(mut map) = LIVE_SESSIONS.lock() else {
            return 0;
        };
        let now = Instant::now();
        let mut batch = Vec::new();
        for entry in map.values_mut() {
            if entry.dirty && now.saturating_duration_since(entry.last_flushed) >= min_age {
                entry.dirty = false;
                entry.last_flushed = now;
                batch.push(entry.session.clone());
            }
        }
        batch
    };
    let count = to_write.len();
    for sess in to_write {
        save(&sess);
    }
    count
}

/// Limpia prefijos internos de delegación (`[Solo lectura · ...]`, `[COCKPIT_BLOCKED]`,
/// hints de herramientas RO, `TAREA:`, etc.) preservando saltos de línea del prompt real.
pub fn clean_subagent_prompt(raw: &str) -> String {
    let mut s = raw.trim();
    loop {
        let before = s;
        if s.starts_with('[')
            && let Some(end) = s.find(']')
            && end < 120
        {
            s = s[end + 1..].trim_start();
        }
        if s.starts_with("Para archivos usa ")
            && let Some(end) = s.find("No ejecutes comandos.")
        {
            s = s[end + "No ejecutes comandos.".len()..].trim_start();
        }
        for prefix in [
            "Si no se indica un formato, responde breve.",
            "Resume archivos, pruebas y bloqueos.",
            "Si te bloquea un error o falta de acceso, empieza la respuesta final con [COCKPIT_BLOCKED] y explica la causa.",
            "Responde como arquitecto senior: diagnóstico directo, riesgos concretos y recomendación accionable en <=15 líneas. No edites archivos.",
            "PREGUNTA:",
            "TAREA:",
        ] {
            if let Some(rest) = s.strip_prefix(prefix) {
                s = rest.trim_start();
            }
        }
        if s == before {
            break;
        }
    }
    let trimmed = s.trim();
    if trimmed.is_empty() {
        raw.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

/// Limpia prefijos internos de delegación (`[Solo lectura · ...]`, `TAREA:`, etc.)
/// para mostrar el objetivo real del subagente en una sola línea compacta.
pub fn clean_subagent_title(raw: &str) -> String {
    let stripped = clean_subagent_prompt(raw);
    let clean: String = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = if clean.is_empty() {
        raw.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        clean
    };
    if clean.chars().count() <= 110 {
        return clean;
    }
    let truncated: String = clean.chars().take(108).collect();
    if let Some((head, _)) = truncated.rsplit_once(' ')
        && head.chars().count() >= 40
    {
        format!("{head}…")
    } else {
        format!("{truncated}…")
    }
}

pub(super) fn session_path(id: &str) -> PathBuf {
    app_data_dir()
        .join("active_sessions")
        .join(format!("{id}.json"))
}

fn cancel_marker_path(id: &str) -> PathBuf {
    app_data_dir()
        .join("active_sessions")
        .join(format!("{id}.cancel"))
}

/// Returns `true` while a session has not reached a terminal status.
pub fn is_session_running(session: &ActiveSession) -> bool {
    !matches!(
        session.status.as_str(),
        "Listo" | "Interrumpido" | "Error"
    )
}

/// Writes a cross-process cancel marker so `wait_delegated_child` terminates promptly.
pub fn request_cancel(id: &str) {
    if id.trim().is_empty() {
        return;
    }
    let _ = atomic_write_bytes(&cancel_marker_path(id), b"1");
}

/// Checks whether external cancellation was requested for `id`.
pub fn is_cancel_requested(id: &str) -> bool {
    !id.trim().is_empty() && cancel_marker_path(id).is_file()
}

/// Removes the cancel marker once the session has finalized.
pub fn clear_cancel_marker(id: &str) {
    if !id.trim().is_empty() {
        let _ = std::fs::remove_file(cancel_marker_path(id));
    }
}

/// Cancels a single running session: writes its cancel marker, terminates its process tree
/// if running in another process, and marks it `"Interrumpido"` immediately.
pub fn cancel_session(run_id: &str, reason: &str) -> bool {
    let Some(sess) = read(run_id) else {
        return false;
    };
    if !is_session_running(&sess) {
        clear_cancel_marker(run_id);
        return false;
    }
    request_cancel(run_id);
    if sess.pid != 0 && sess.pid != std::process::id() {
        let _ = crate::resource_guard::kill_pid_tree(sess.pid);
        crate::resource_guard::reap_agent_pgid(sess.pid);
    }
    let msg = if reason.trim().is_empty() {
        "Detenido por el usuario"
    } else {
        reason.trim()
    };
    // Keep the `.cancel` marker on disk so the owning `wait_delegated_child` loop still
    // observes cancellation and never overwrites `"Interrumpido"` with `"Listo"`.
    finish_with_preview_inner(run_id, false, Some(msg.to_string()), false);
    true
}

/// Cancels all running delegated subagents belonging to `thread_id` and/or `parent_run_id`.
pub fn cancel_delegated_sessions_for_thread(
    thread_id: Option<&str>,
    parent_run_id: Option<&str>,
    reason: &str,
) -> Vec<String> {
    let tid = thread_id.map(str::trim).filter(|s| !s.is_empty());
    let prun = parent_run_id.map(str::trim).filter(|s| !s.is_empty());
    if tid.is_none() && prun.is_none() {
        return Vec::new();
    }
    let mut cancelled = Vec::new();
    for s in sessions() {
        if s.parent_run.is_none() || !is_session_running(&s) {
            continue;
        }
        let matches_parent = prun.is_some_and(|p| s.parent_run.as_deref() == Some(p));
        let matches_thread = tid.is_some_and(|t| s.thread_id == t);
        if (matches_parent || matches_thread) && cancel_session(&s.run_id, reason) {
            cancelled.push(s.run_id);
        }
    }
    cancelled
}

fn save(session: &ActiveSession) {
    if let Ok(bytes) = serde_json::to_vec(session) {
        let _ = atomic_write_bytes(&session_path(&session.run_id), &bytes);
    }
}

/// Registra el inicio de una sesión usando el PID del proceso actual.
pub fn begin(spec: &AgentLaunchSpec) {
    begin_with_pid(spec, std::process::id());
}

/// Registra el inicio de una sesión asociándola al `pid` especificado.
pub fn begin_with_pid(spec: &AgentLaunchSpec, pid: u32) {
    let env = |key: &str| {
        spec.env
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .or_else(|| std::env::var(key).ok())
    };
    let now = chrono::Utc::now().timestamp();
    let raw_prompt = env("COCKPIT_SUBAGENT_TASK")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| clean_subagent_prompt(&spec.prompt));
    let prompt_clean = clip_utf8_bytes(&raw_prompt, MAX_SESSION_PROMPT_BYTES);
    let session = ActiveSession {
        run_id: spec.id.to_string(),
        thread_id: env("COCKPIT_THREAD_ID").unwrap_or_default(),
        parent_run: env("COCKPIT_PARENT_RUN"),
        title: clean_subagent_title(&prompt_clean),
        working_dir: spec.working_dir.clone(),
        engine: spec.kind.executable_name().into(),
        model: spec.model.clone().unwrap_or_default(),
        pid,
        started_at: now,
        heartbeat_at: now,
        activity: vec![],
        active_files: vec![],
        modified_files: vec![],
        status: "Trabajando".into(),
        input_tokens: 0,
        output_tokens: 0,
        result_preview: None,
        prompt_text: prompt_clean,
        thinking_text: String::new(),
        response_text: String::new(),
    };
    if let Ok(mut map) = LIVE_SESSIONS.lock() {
        map.insert(
            session.run_id.clone(),
            LiveSessionEntry {
                session: session.clone(),
                dirty: false,
                last_flushed: Instant::now(),
            },
        );
    }
    save(&session);
}

/// Actualiza el timestamp de actividad (`heartbeat_at`) de una sesión en curso sin I/O en disco.
pub fn heartbeat(id: &str) {
    let now = chrono::Utc::now().timestamp();
    let updated = if let Ok(mut map) = LIVE_SESSIONS.lock() {
        if let Some(entry) = map.get_mut(id) {
            entry.session.heartbeat_at = now;
            entry.dirty = true;
            true
        } else {
            false
        }
    } else {
        false
    };
    if updated {
        notify_flusher();
    }
}

fn read(id: &str) -> Option<ActiveSession> {
    if let Ok(map) = LIVE_SESSIONS.lock()
        && let Some(entry) = map.get(id)
    {
        return Some(entry.session.clone());
    }
    read_file(&session_path(id))
}

/// Obtiene el registro persistido (o vivo en memoria) de una sesión por `id`.
pub fn session(id: &str) -> Option<ActiveSession> {
    read(id)
}

/// Registra que la sesión `run_id` leyó o modificó `file`.
pub fn record_file_touch(run_id: &str, file: &Path, modified: bool) {
    let now = chrono::Utc::now().timestamp();
    let updated_in_mem = if let Ok(mut map) = LIVE_SESSIONS.lock() {
        if let Some(entry) = map.get_mut(run_id) {
            entry.session.heartbeat_at = now;
            let target = normalize_lexical(&entry.session.working_dir.join(file));
            if !entry.session.active_files.contains(&target) {
                entry.session.active_files.push(target.clone());
            }
            if modified && !entry.session.modified_files.contains(&target) {
                entry.session.modified_files.push(target);
            }
            entry.dirty = true;
            true
        } else {
            false
        }
    } else {
        false
    };
    if updated_in_mem {
        notify_flusher();
        return;
    }
    // Cross-process fallback (e.g. MCP child recording file touch for parent's run_id).
    const CROSS_PROC_TOUCH_THROTTLE: Duration = Duration::from_secs(2);
    static CROSS_PROC_TOUCH_CACHE: LazyLock<
        Mutex<HashMap<String, (Instant, HashSet<String>, HashSet<String>)>>,
    > = LazyLock::new(|| Mutex::new(HashMap::new()));

    let touch_key = normalize_lexical(file);
    if !cfg!(test)
        && let Ok(mut guard) = CROSS_PROC_TOUCH_CACHE.lock()
        && let Some((last_flush, reads, mods)) = guard.get_mut(run_id)
    {
        let already_read = reads.contains(&touch_key);
        let already_mod = mods.contains(&touch_key);
        if !modified {
            if already_read || last_flush.elapsed() < CROSS_PROC_TOUCH_THROTTLE {
                reads.insert(touch_key);
                return;
            }
        } else if already_mod && last_flush.elapsed() < CROSS_PROC_TOUCH_THROTTLE {
            return;
        }
    }

    let Some(mut session) = read_file(&session_path(run_id)) else {
        return;
    };
    session.heartbeat_at = now;
    let target = normalized(&session.working_dir.join(file));
    if !session.active_files.contains(&target) {
        session.active_files.push(target.clone());
    }
    if modified && !session.modified_files.contains(&target) {
        session.modified_files.push(target.clone());
    }
    save(&session);

    if !cfg!(test)
        && let Ok(mut guard) = CROSS_PROC_TOUCH_CACHE.lock()
    {
        if guard.len() >= 32 && !guard.contains_key(run_id) {
            guard.retain(|_, (ts, _, _)| ts.elapsed() < Duration::from_secs(300));
        }
        let entry = guard
            .entry(run_id.to_string())
            .or_insert_with(|| (Instant::now(), HashSet::new(), HashSet::new()));
        entry.0 = Instant::now();
        entry.1.insert(touch_key.clone());
        entry.1.insert(target.clone());
        if modified {
            entry.2.insert(touch_key);
            entry.2.insert(target);
        }
    }
}

fn read_file(file: &Path) -> Option<ActiveSession> {
    for attempt in 0..8 {
        match std::fs::read(file) {
            Ok(bytes) => return serde_json::from_slice(&bytes).ok(),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && attempt < 7 => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
    None
}

fn overlay_live_sessions(disk: Vec<ActiveSession>) -> Vec<ActiveSession> {
    let live_snapshot: Vec<ActiveSession> = LIVE_SESSIONS
        .lock()
        .map(|map| map.values().map(|e| e.session.clone()).collect())
        .unwrap_or_default();
    if live_snapshot.is_empty() {
        return disk;
    }
    let mut by_id: HashMap<String, ActiveSession> =
        disk.into_iter().map(|s| (s.run_id.clone(), s)).collect();
    for s in live_snapshot {
        by_id.insert(s.run_id.clone(), s);
    }
    by_id.into_values().collect()
}

/// Lista todas las sesiones almacenadas en `active_sessions/` y en memoria.
pub fn sessions() -> Vec<ActiveSession> {
    let disk: Vec<ActiveSession> = std::fs::read_dir(app_data_dir().join("active_sessions"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| read_file(&e.path()))
        .collect();
    overlay_live_sessions(disk)
}

/// Ruta rápida para polling de UI: cachea por `mtime` del directorio `active_sessions/`
/// y omite archivos antiguos por `mtime` antes de leer JSON.
pub fn recent_delegated_sessions(max_age_secs: u64) -> Vec<ActiveSession> {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant, SystemTime};

    static DISK_CACHE: OnceLock<Mutex<Option<(Option<SystemTime>, u64, Instant, Vec<ActiveSession>)>>> =
        OnceLock::new();
    let dir = app_data_dir().join("active_sessions");
    let dir_mtime = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
    let disk: Vec<ActiveSession> = if !cfg!(test)
        && let Ok(guard) = DISK_CACHE.get_or_init(|| Mutex::new(None)).lock()
        && let Some((prev_mtime, prev_age, at, ref cached)) = *guard
        && prev_mtime == dir_mtime
        && prev_age == max_age_secs
        && at.elapsed() < Duration::from_millis(300)
    {
        cached.clone()
    } else {
        let cutoff = SystemTime::now().checked_sub(Duration::from_secs(max_age_secs));
        let fresh: Vec<ActiveSession> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter(|e| {
                let Some(cutoff) = cutoff else { return true };
                e.metadata()
                    .and_then(|m| m.modified())
                    .map(|mtime| mtime >= cutoff)
                    .unwrap_or(true)
            })
            .filter_map(|e| read_file(&e.path()))
            .collect();
        if !cfg!(test)
            && let Ok(mut guard) = DISK_CACHE.get_or_init(|| Mutex::new(None)).lock()
        {
            *guard = Some((dir_mtime, max_age_secs, Instant::now(), fresh.clone()));
        }
        fresh
    };
    overlay_live_sessions(disk)
        .into_iter()
        .filter(|s| s.parent_run.is_some())
        .collect()
}

/// Elimina registros de sesiones antiguos para evitar crecimiento indefinido en disco.
/// Los subagentes delegados finalizados se purgan más rápido (máx. 30 min) junto a sus steers
/// en `peer_inbox/`, y también se barren archivos `.tmp*` huérfanos en `active_sessions/`.
pub fn prune_stale_sessions(max_age_secs: u64) {
    let app_dir = app_data_dir();
    let now = std::time::SystemTime::now();
    let Some(cutoff) = now.checked_sub(std::time::Duration::from_secs(max_age_secs)) else {
        return;
    };
    let subagent_cutoff = now.checked_sub(std::time::Duration::from_secs(max_age_secs.min(1800)));
    let tmp_cutoff = now.checked_sub(std::time::Duration::from_secs(300));
    for entry in std::fs::read_dir(app_dir.join("active_sessions"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(mtime) = meta.modified() else {
            continue;
        };
        if name.starts_with(".tmp") {
            if tmp_cutoff.is_some_and(|c| mtime < c) {
                let _ = std::fs::remove_file(&p);
            }
            continue;
        }
        if !p.extension().is_some_and(|x| x == "json" || x == "cancel") {
            continue;
        }
        if mtime < cutoff {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                super::messaging::remove_subagent_steers_in(&app_dir, stem);
            }
            let _ = std::fs::remove_file(&p);
            continue;
        }
        if p.extension().is_some_and(|x| x == "json")
            && subagent_cutoff.is_some_and(|c| mtime < c)
            && let Some(sess) = read_file(&p)
            && sess.parent_run.is_some()
            && !is_session_running(&sess)
        {
            super::messaging::remove_subagent_steers_in(&app_dir, &sess.run_id);
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(p.with_extension("cancel"));
        }
    }
    let _ = super::messaging::prune_stale_subagent_steers_in(&app_dir, max_age_secs.min(1800));
}

/// Purga de memoria y disco todos los artefactos de subagentes finalizados (`active_sessions/`,
/// `peer_inbox/` y `bg_delegates/`) cuyo chat padre ya avanzó suficientes turnos.
pub fn purge_session_artifacts(run_ids: &[String]) -> usize {
    purge_session_artifacts_in(&app_data_dir(), run_ids)
}

/// Variante parametrizable por `app_dir` para pruebas unitarias.
pub fn purge_session_artifacts_in(app_dir: &Path, run_ids: &[String]) -> usize {
    if run_ids.is_empty() {
        return 0;
    }
    let mut target_ids = HashSet::with_capacity(run_ids.len());
    let mut removed = 0usize;
    let active_dir = app_dir.join("active_sessions");
    for raw_id in run_ids {
        let id = raw_id.trim();
        if id.is_empty() {
            continue;
        }
        // Nunca purgar una sesión todavía viva en `LIVE_SESSIONS`.
        if let Ok(mut map) = LIVE_SESSIONS.lock()
            && let Some(entry) = map.get(id)
        {
            if is_session_running(&entry.session) {
                continue;
            }
            map.remove(id);
        }
        let safe: String = id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let json_path = active_dir.join(format!("{safe}.json"));
        if read_file(&json_path).is_some_and(|s| is_session_running(&s)) {
            continue;
        }
        target_ids.insert(id.to_string());
        if std::fs::remove_file(&json_path).is_ok() {
            removed += 1;
        }
        let _ = std::fs::remove_file(active_dir.join(format!("{safe}.cancel")));
        super::messaging::remove_subagent_steers_in(app_dir, id);
    }
    if target_ids.is_empty() {
        return removed;
    }
    // Borrar también los JSON finalizados de `bg_delegates/` vinculados a estos `run_id`.
    for entry in std::fs::read_dir(app_dir.join("bg_delegates"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&p) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if val.get("status").and_then(|v| v.as_str()) == Some("running") {
            continue;
        }
        let matches = val
            .get("run_id")
            .and_then(|v| v.as_str())
            .is_some_and(|r| target_ids.contains(r))
            || val
                .get("task_id")
                .and_then(|v| v.as_str())
                .is_some_and(|t| target_ids.contains(t));
        if matches && std::fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Devuelve únicamente sesiones en estado `"Trabajando"` con heartbeat reciente (< 15s),
/// cacheando las lecturas de disco por `dir_mtime` + TTL de 2s (superponiendo `LIVE_SESSIONS`).
pub fn active_sessions() -> Vec<ActiveSession> {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant, SystemTime};

    static DISK_CACHE: OnceLock<Mutex<Option<(Option<SystemTime>, Instant, Vec<ActiveSession>)>>> =
        OnceLock::new();
    let now = chrono::Utc::now().timestamp();
    let dir = app_data_dir().join("active_sessions");
    let dir_mtime = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
    let disk: Vec<ActiveSession> = if !cfg!(test)
        && let Ok(guard) = DISK_CACHE.get_or_init(|| Mutex::new(None)).lock()
        && let Some((prev_mtime, at, ref cached)) = *guard
        && prev_mtime == dir_mtime
        && at.elapsed() < Duration::from_secs(2)
    {
        cached.clone()
    } else {
        let cutoff = SystemTime::now().checked_sub(Duration::from_secs(120));
        let fresh: Vec<ActiveSession> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter(|e| {
                let Some(cutoff) = cutoff else { return true };
                e.metadata()
                    .and_then(|m| m.modified())
                    .map(|mtime| mtime >= cutoff)
                    .unwrap_or(true)
            })
            .filter_map(|e| read_file(&e.path()))
            .collect();
        if !cfg!(test)
            && let Ok(mut guard) = DISK_CACHE.get_or_init(|| Mutex::new(None)).lock()
        {
            *guard = Some((dir_mtime, Instant::now(), fresh.clone()));
        }
        fresh
    };
    overlay_live_sessions(disk)
        .into_iter()
        .filter(|s| s.status == "Trabajando" && now - s.heartbeat_at < 15)
        .collect()
}

/// Marca una sesión como finalizada y libera los locks del hilo asociado.
pub fn finish(id: &str, success: bool) {
    finish_with_preview(id, success, None);
}

/// Marca una sesión como finalizada guardando un resumen opcional del resultado (máx. 600 chars).
pub fn finish_with_preview(id: &str, success: bool, preview: Option<String>) {
    finish_with_preview_inner(id, success, preview, true);
}

fn finish_with_preview_inner(
    id: &str,
    success: bool,
    preview: Option<String>,
    clear_marker: bool,
) {
    let was_cancelled = is_cancel_requested(id);
    let effective_success = success && !was_cancelled;
    let removed = LIVE_SESSIONS
        .lock()
        .ok()
        .and_then(|mut map| map.remove(id))
        .map(|entry| entry.session);
    if let Some(mut session) = removed.or_else(|| read_file(&session_path(id))) {
        let tid = session.thread_id.clone();
        session.heartbeat_at = chrono::Utc::now().timestamp();
        session.status = if effective_success {
            "Listo"
        } else {
            "Interrumpido"
        }
        .into();
        if let Some(p) = preview
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            let clipped: String = p.chars().take(600).collect();
            session.result_preview = Some(clipped);
            if session.response_text.trim().is_empty() || p.len() > session.response_text.len() {
                session.response_text = clip_utf8_bytes(&p, MAX_SESSION_RESPONSE_BYTES);
            }
        }
        save(&session);
        if !tid.is_empty() {
            release_all_locks_for_thread(&tid);
        }
    }
    if was_cancelled && clear_marker {
        clear_cancel_marker(id);
    }
}

/// Actualiza archivos tocados, tokens y actividad reciente en memoria (cero I/O en disco y
/// cero `canonicalize()` en hilos Tokio); un flusher en segundo plano persiste cambios cada ~2.5s.
pub fn observe(event: &AgentEvent) {
    let (id, change) = match event {
        AgentEvent::FileTouched {
            agent_id,
            path,
            modified,
            ..
        } => (agent_id, Some((path, *modified))),
        AgentEvent::Usage { agent_id, .. }
        | AgentEvent::ToolActivity { agent_id, .. }
        | AgentEvent::MarkdownDelta { agent_id, .. }
        | AgentEvent::ThinkingDelta { agent_id, .. }
        | AgentEvent::Error { agent_id, .. } => (agent_id, None),
        _ => return,
    };
    let id_str = id.to_string();
    let now = chrono::Utc::now().timestamp();
    let updated = if let Ok(mut map) = LIVE_SESSIONS.lock() {
        if let Some(entry) = map.get_mut(&id_str) {
            let session = &mut entry.session;
            session.heartbeat_at = now;
            if let Some((file, modified)) = change {
                let target = normalize_lexical(&session.working_dir.join(file));
                if !session.active_files.contains(&target) {
                    session.active_files.push(target.clone());
                }
                if modified && !session.modified_files.contains(&target) {
                    session.modified_files.push(target);
                }
            }
            match event {
                AgentEvent::Usage {
                    input_tokens,
                    output_tokens,
                    ..
                } => {
                    session.input_tokens += input_tokens;
                    session.output_tokens += output_tokens;
                }
                AgentEvent::ToolActivity {
                    tool_name, summary, ..
                } => {
                    session
                        .activity
                        .push(orchestrator_core::agent::friendly_activity(
                            tool_name, summary,
                        ));
                    if session.activity.len() > MAX_SESSION_ACTIVITY_ITEMS {
                        session.activity.remove(0);
                    }
                }
                AgentEvent::MarkdownDelta { markdown, .. } => {
                    append_capped_utf8(
                        &mut session.response_text,
                        markdown,
                        MAX_SESSION_RESPONSE_BYTES,
                        "\n…[truncado]",
                    );
                }
                AgentEvent::ThinkingDelta { thought, .. } => {
                    append_capped_utf8(
                        &mut session.thinking_text,
                        thought,
                        MAX_SESSION_THINKING_BYTES,
                        "",
                    );
                }
                AgentEvent::Error { message, .. } => {
                    let short: String = message.trim().chars().take(180).collect();
                    if !short.is_empty() {
                        session.activity.push(format!("⚠ {short}"));
                        if session.activity.len() > MAX_SESSION_ACTIVITY_ITEMS {
                            session.activity.remove(0);
                        }
                    }
                }
                _ => {}
            }
            entry.dirty = true;
            true
        } else {
            false
        }
    } else {
        false
    };
    if updated {
        notify_flusher();
    }
}

/// Pure lexical path normalization (zero filesystem syscalls / zero `canonicalize()`).
pub(super) fn normalize_lexical(path: &Path) -> String {
    let mut stack: Vec<std::ffi::OsString> = Vec::new();
    let mut has_root = false;
    let mut prefix_str: Option<String> = None;

    for comp in path.components() {
        match comp {
            Component::Prefix(p) => {
                let raw = p.as_os_str().to_string_lossy().replace('\\', "/");
                let cleaned = raw
                    .strip_prefix("//?/")
                    .or_else(|| raw.strip_prefix("//./"))
                    .unwrap_or(&raw);
                prefix_str = Some(cleaned.to_string());
            }
            Component::RootDir => {
                has_root = true;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if let Some(last) = stack.last()
                    && last.to_str() != Some("..")
                {
                    stack.pop();
                } else if !has_root {
                    stack.push(std::ffi::OsString::from(".."));
                }
            }
            Component::Normal(seg) => {
                stack.push(seg.to_os_string());
            }
        }
    }

    let mut out = String::new();
    if let Some(p) = prefix_str {
        out.push_str(&p);
    }
    if has_root {
        out.push('/');
    }
    for (idx, seg) in stack.iter().enumerate() {
        if idx > 0 {
            out.push('/');
        }
        out.push_str(&seg.to_string_lossy());
    }
    let trimmed = out.strip_prefix("//?/").unwrap_or(&out);
    if cfg!(windows) {
        trimmed.to_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// Normaliza rutas para comparación consistente entre Windows, macOS y Linux.
pub(super) fn normalized(path: &Path) -> String {
    let raw = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/");
    let value = raw.strip_prefix("//?/").unwrap_or(&raw);
    if cfg!(windows) {
        value.to_lowercase()
    } else {
        value.to_string()
    }
}

/// Comprueba si otro hilo activo ha modificado `file`.
pub fn conflict(file: &Path, own_thread: &str) -> Option<ActiveSession> {
    let file_canon = normalized(file);
    let file_lex = normalize_lexical(file);
    active_sessions().into_iter().find(|s| {
        s.thread_id != own_thread
            && s.modified_files
                .iter()
                .any(|m| m == &file_canon || m == &file_lex)
    })
}

/// Formatea un bloque compacto de contexto con otras sesiones paralelas activas,
/// agrupado por `thread_id` (sin filas duplicadas por subagentes del mismo hilo).
pub fn context(own_thread: &str) -> String {
    format_sessions_context(active_sessions(), own_thread, None)
}

/// Variante de [`context`] filtrada al mismo workspace/repo para evitar fugas entre proyectos.
pub fn context_for_workspace(own_thread: &str, own_working_dir: &Path) -> String {
    let own_norm = normalize_lexical(own_working_dir);
    format_sessions_context(active_sessions(), own_thread, Some(own_norm.as_str()))
}

fn format_sessions_context(
    sessions: Vec<ActiveSession>,
    own_thread: &str,
    scope_dir_norm: Option<&str>,
) -> String {
    let mut grouped: Vec<(String, String, String, String, Vec<String>, std::collections::HashSet<String>)> =
        Vec::new();
    for s in sessions {
        let tid = s.thread_id.trim();
        if tid.is_empty() || tid == own_thread {
            continue;
        }
        if let Some(scope) = scope_dir_norm
            && !scope.is_empty()
        {
            let other_norm = normalize_lexical(&s.working_dir);
            let same_or_nested = other_norm == scope
                || other_norm.starts_with(&format!("{scope}/"))
                || scope.starts_with(&format!("{other_norm}/"));
            if !same_or_nested {
                continue;
            }
        }
        let entry = if let Some(existing) = grouped.iter_mut().find(|g| g.0 == tid) {
            existing
        } else {
            grouped.push((
                tid.to_string(),
                s.engine.clone(),
                s.model.clone(),
                s.working_dir.display().to_string(),
                Vec::new(),
                std::collections::HashSet::new(),
            ));
            grouped.last_mut().expect("just pushed")
        };
        for f in &s.modified_files {
            let slash = f.replace('\\', "/");
            let clean = slash.strip_prefix("//?/").unwrap_or(&slash).to_string();
            if clean.is_empty() {
                continue;
            }
            let key = if cfg!(windows) {
                clean.to_lowercase()
            } else {
                clean.clone()
            };
            if entry.5.insert(key) {
                entry.4.push(clean);
            }
        }
    }
    let others: Vec<String> = grouped
        .into_iter()
        .map(|(tid, engine, model, cwd, unique_files, _)| {
            let files_str = if unique_files.is_empty() {
                "none".to_string()
            } else if unique_files.len() > 8 {
                let extra = unique_files.len() - 8;
                format!("{} (+{extra} more)", unique_files[..8].join(", "))
            } else {
                unique_files.join(", ")
            };
            format!("{tid} | {engine}/{model} | {cwd} | files: {files_str}")
        })
        .collect();
    if others.is_empty() {
        String::new()
    } else {
        format!(
            "[Parallel sessions]\n{}\nAvoid editing locked files. Use fs_patch (enforces TTL locks) and pc_run_command_queued for heavy builds.",
            others.join("\n")
        )
    }
}

#[cfg(test)]
mod in_memory_flush_tests {
    use super::*;

    #[test]
    fn active_session_observes_in_memory_debounces_disk_and_flushes_on_finish() {
        let mut spec = AgentLaunchSpec::new(
            orchestrator_core::AgentKind::ClaudeCode,
            "debounce test",
            std::env::temp_dir(),
        );
        let id = spec.id.to_string();
        spec.env.push(("COCKPIT_THREAD_ID".into(), id.clone()));
        begin(&spec);

        let disk_path = session_path(&id);
        let initial_disk = read_file(&disk_path).expect("begin writes initial session");
        assert_eq!(initial_disk.input_tokens, 0);

        // Observe updates RAM immediately without synchronously rewriting disk.
        let touched = std::env::temp_dir().join(format!("debounce-file-{id}.rs"));
        observe(&AgentEvent::Usage {
            agent_id: spec.id,
            input_tokens: 1200,
            output_tokens: 300,
            cache_tokens: 0,
            thinking_tokens: 0,
            cost_usd: None,
            timestamp: chrono::Utc::now(),
        });
        observe(&AgentEvent::FileTouched {
            agent_id: spec.id,
            path: touched.to_string_lossy().into(),
            modified: true,
            snippet: None,
            timestamp: chrono::Utc::now(),
        });

        let in_mem = session(&id).expect("in-memory session must reflect observe immediately");
        assert_eq!(in_mem.input_tokens, 1200);
        assert_eq!(in_mem.output_tokens, 300);
        assert_eq!(in_mem.modified_files.len(), 1);
        assert!(conflict(&touched, "other-thread").is_some());

        // With a large debounce threshold, our dirty entry must stay in RAM and NOT rewrite disk.
        let _ = flush_dirty_sessions_with_min_age(Duration::from_secs(60));
        assert!(
            LIVE_SESSIONS.lock().unwrap().get(&id).is_some_and(|e| e.dirty),
            "entry must remain dirty during debounce window"
        );
        let still_old = read_file(&disk_path).expect("disk file exists");
        assert_eq!(still_old.input_tokens, 0, "disk must remain untouched during debounce window");

        // Once debounce elapses (min_age = 0), dirty session flushes to disk and becomes clean.
        assert!(flush_dirty_sessions_with_min_age(Duration::ZERO) >= 1);
        assert!(
            LIVE_SESSIONS.lock().unwrap().get(&id).is_some_and(|e| !e.dirty),
            "entry must be marked clean after flush"
        );
        let after_flush = read_file(&disk_path).expect("flushed disk file");
        assert_eq!(after_flush.input_tokens, 1200);
        assert_eq!(after_flush.output_tokens, 300);
        assert_eq!(after_flush.modified_files.len(), 1);

        // Clean entry must not be rewritten again.
        let mtime_before = std::fs::metadata(&disk_path).unwrap().modified().unwrap();
        let _ = flush_dirty_sessions_with_min_age(Duration::ZERO);
        let mtime_after = std::fs::metadata(&disk_path).unwrap().modified().unwrap();
        assert_eq!(mtime_before, mtime_after, "clean session must not be rewritten");

        // Finishing flushes final status immediately and unregisters from LIVE_SESSIONS.
        finish_with_preview(&id, true, Some("all green".into()));
        assert!(!LIVE_SESSIONS.lock().unwrap().contains_key(&id));
        let finished = read_file(&disk_path).expect("finished disk file");
        assert_eq!(finished.status, "Listo");
        assert_eq!(finished.result_preview.as_deref(), Some("all green"));
        let _ = std::fs::remove_file(disk_path);
    }

    #[test]
    fn context_deduplicates_shared_thread_and_filters_unrelated_workspaces() {
        let dir_a = std::env::temp_dir().join("cockpit-coord-ws-a");
        let dir_b = std::env::temp_dir().join("cockpit-coord-ws-b");
        let nonce = std::process::id();
        let tid_shared = format!("test-shared-{nonce}");
        let tid_other = format!("test-other-{nonce}");

        let mut s1 = AgentLaunchSpec::new(orchestrator_core::AgentKind::ClaudeCode, "sub1", dir_a.clone());
        s1.env.push(("COCKPIT_THREAD_ID".into(), tid_shared.clone()));
        let mut s2 = AgentLaunchSpec::new(orchestrator_core::AgentKind::ClaudeCode, "sub2", dir_a.clone());
        s2.env.push(("COCKPIT_THREAD_ID".into(), tid_shared.clone()));
        let mut s3 = AgentLaunchSpec::new(orchestrator_core::AgentKind::CodexCli, "other-ws", dir_b.clone());
        s3.env.push(("COCKPIT_THREAD_ID".into(), tid_other.clone()));

        let id1 = s1.id.to_string();
        let id2 = s2.id.to_string();
        let id3 = s3.id.to_string();
        begin(&s1);
        begin(&s2);
        begin(&s3);

        let f1 = dir_a.join("src/a.rs");
        let f2 = dir_a.join("src/b.rs");
        let f3 = dir_b.join("src/c.rs");
        for (aid, p) in [(s1.id, &f1), (s2.id, &f2), (s3.id, &f3)] {
            observe(&AgentEvent::FileTouched {
                agent_id: aid,
                path: p.to_string_lossy().into(),
                modified: true,
                snippet: None,
                timestamp: chrono::Utc::now(),
            });
        }

        let ctx_a = context_for_workspace("own-thread", &dir_a);
        assert_eq!(
            ctx_a.matches(&tid_shared).count(),
            1,
            "shared thread_id subagents must collapse to 1 row: {ctx_a}"
        );
        assert!(ctx_a.contains("src/a.rs") && ctx_a.contains("src/b.rs"));
        assert!(
            !ctx_a.contains(&tid_other),
            "unrelated workspace session must be filtered out: {ctx_a}"
        );

        for id in [id1, id2, id3] {
            finish_with_preview(&id, true, None);
            let _ = std::fs::remove_file(session_path(&id));
        }
    }
}
