//! Ciclo de vida de sesiones activas (`active_sessions/*.json`), heartbeats y detección de conflictos.

use std::path::{Path, PathBuf};

use orchestrator_core::{AgentEvent, AgentLaunchSpec};

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};

use super::ActiveSession;
use super::leases::release_all_locks_for_thread;

/// Limpia prefijos internos de delegación (`[Solo lectura · ...]`, `TAREA:`, etc.)
/// para mostrar el objetivo real del subagente en la interfaz.
pub fn clean_subagent_title(raw: &str) -> String {
    let mut s = raw.trim();
    loop {
        let before = s;
        if s.starts_with('[')
            && let Some(end) = s.find(']')
            && end < 80
        {
            s = s[end + 1..].trim_start();
        }
        for prefix in [
            "Si no se indica un formato, responde breve.",
            "Resume archivos, pruebas y bloqueos.",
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
    let clean: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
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
    save(&ActiveSession {
        run_id: spec.id.to_string(),
        thread_id: env("COCKPIT_THREAD_ID").unwrap_or_default(),
        parent_run: env("COCKPIT_PARENT_RUN"),
        title: clean_subagent_title(&spec.prompt),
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
    });
}

/// Actualiza el timestamp de actividad (`heartbeat_at`) de una sesión en curso.
pub fn heartbeat(id: &str) {
    if let Some(mut session) = read(id) {
        session.heartbeat_at = chrono::Utc::now().timestamp();
        save(&session);
    }
}

fn read(id: &str) -> Option<ActiveSession> {
    read_file(&session_path(id))
}

/// Obtiene el registro persistido de una sesión por `id`.
pub fn session(id: &str) -> Option<ActiveSession> {
    read(id)
}

/// Registra que la sesión `run_id` leyó o modificó `file`.
pub fn record_file_touch(run_id: &str, file: &Path, modified: bool) {
    let Some(mut session) = read(run_id) else {
        return;
    };
    session.heartbeat_at = chrono::Utc::now().timestamp();
    let target = normalized(&session.working_dir.join(file));
    if !session.active_files.contains(&target) {
        session.active_files.push(target.clone());
    }
    if modified && !session.modified_files.contains(&target) {
        session.modified_files.push(target);
    }
    save(&session);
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

/// Lista todas las sesiones almacenadas en `active_sessions/`.
pub fn sessions() -> Vec<ActiveSession> {
    std::fs::read_dir(app_data_dir().join("active_sessions"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| read_file(&e.path()))
        .collect()
}

/// Ruta rápida para polling de UI: omite archivos antiguos por `mtime` antes de leer JSON.
pub fn recent_delegated_sessions(max_age_secs: u64) -> Vec<ActiveSession> {
    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(max_age_secs));
    std::fs::read_dir(app_data_dir().join("active_sessions"))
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
        .filter(|s| s.parent_run.is_some())
        .collect()
}

/// Elimina registros de sesiones antiguos para evitar crecimiento indefinido en disco.
pub fn prune_stale_sessions(max_age_secs: u64) {
    let Some(cutoff) = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return;
    };
    for entry in std::fs::read_dir(app_data_dir().join("active_sessions"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let p = entry.path();
        if p.extension().is_some_and(|x| x == "json")
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|mtime| mtime < cutoff)
        {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Devuelve únicamente sesiones en estado `"Trabajando"` con heartbeat reciente (< 15s).
pub fn active_sessions() -> Vec<ActiveSession> {
    let now = chrono::Utc::now().timestamp();
    let cutoff = std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(120));
    std::fs::read_dir(app_data_dir().join("active_sessions"))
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
        .filter(|s| s.status == "Trabajando" && now - s.heartbeat_at < 15)
        .collect()
}

/// Marca una sesión como finalizada y libera los locks del hilo asociado.
pub fn finish(id: &str, success: bool) {
    finish_with_preview(id, success, None);
}

/// Marca una sesión como finalizada guardando un resumen opcional del resultado (máx. 600 chars).
pub fn finish_with_preview(id: &str, success: bool, preview: Option<String>) {
    if let Some(mut session) = read(id) {
        let tid = session.thread_id.clone();
        session.status = if success { "Listo" } else { "Interrumpido" }.into();
        if let Some(p) = preview
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            let clipped: String = p.chars().take(600).collect();
            session.result_preview = Some(clipped);
        }
        save(&session);
        if !tid.is_empty() {
            release_all_locks_for_thread(&tid);
        }
    }
}

/// Actualiza archivos tocados, tokens y actividad reciente a partir de un [`AgentEvent`].
pub fn observe(event: &AgentEvent) {
    let (id, change) = match event {
        AgentEvent::FileTouched {
            agent_id,
            path,
            modified,
            ..
        } => (agent_id, Some((path, modified))),
        AgentEvent::Usage { agent_id, .. } | AgentEvent::ToolActivity { agent_id, .. } => {
            (agent_id, None)
        }
        _ => return,
    };
    let Some(mut session) = read(&id.to_string()) else {
        return;
    };
    session.heartbeat_at = chrono::Utc::now().timestamp();
    if let Some((file, modified)) = change {
        let file = normalized(&session.working_dir.join(file));
        if !session.active_files.contains(&file) {
            session.active_files.push(file.clone());
        }
        if *modified && !session.modified_files.contains(&file) {
            session.modified_files.push(file);
        }
    }
    if let AgentEvent::Usage {
        input_tokens,
        output_tokens,
        ..
    } = event
    {
        session.input_tokens += input_tokens;
        session.output_tokens += output_tokens;
    }
    if let AgentEvent::ToolActivity {
        tool_name, summary, ..
    } = event
    {
        session
            .activity
            .push(orchestrator_core::agent::friendly_activity(
                tool_name, summary,
            ));
        if session.activity.len() > 10 {
            session.activity.remove(0);
        }
    }
    save(&session);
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
    let file = normalized(file);
    active_sessions()
        .into_iter()
        .find(|s| s.thread_id != own_thread && s.modified_files.contains(&file))
}

/// Formatea un bloque compacto de contexto con otras sesiones paralelas activas.
pub fn context(own_thread: &str) -> String {
    let others = active_sessions()
        .into_iter()
        .filter(|s| s.thread_id != own_thread)
        .map(|s| {
            let mut seen = std::collections::HashSet::new();
            let mut unique_files: Vec<String> = Vec::new();
            for f in &s.modified_files {
                let slash = f.replace('\\', "/");
                let clean = slash.strip_prefix("//?/").unwrap_or(&slash).to_string();
                let key = if cfg!(windows) {
                    clean.to_lowercase()
                } else {
                    clean.clone()
                };
                if seen.insert(key) {
                    unique_files.push(clean);
                }
            }
            let files_str = if unique_files.len() > 8 {
                let extra = unique_files.len() - 8;
                format!("{} (+{extra} more)", unique_files[..8].join(", "))
            } else {
                unique_files.join(", ")
            };
            format!(
                "{} | {}/{} | {} | files: {}",
                s.thread_id,
                s.engine,
                s.model,
                s.working_dir.display(),
                files_str
            )
        })
        .collect::<Vec<_>>();
    if others.is_empty() {
        String::new()
    } else {
        format!(
            "[Parallel sessions]\n{}\nAvoid editing locked files. Use fs_patch (enforces TTL locks) and pc_run_command_queued for heavy builds.",
            others.join("\n")
        )
    }
}
