//! Recuperación de conversaciones perdidas desde `sessions/trash` y CLIs locales (AGY, Codex, Claude).

use std::path::{Path, PathBuf};

use crate::skills::app_data_dir;

use super::backups::{read_session_jsonl, reconstruct_thread_from_turns};
use super::io::sessions_trash_dir_in;
use super::recovery_agy::{parse_agy_transcript_thread, user_home_dir};
use super::recovery_claude::parse_claude_transcript_thread;
use super::recovery_codex::parse_codex_transcript_thread;
use super::types::{CliRecoveryResult, SavedThread};

fn collect_files_with_ext_recursive(
    dir: &Path,
    ext: &str,
    max_depth: usize,
    out: &mut Vec<PathBuf>,
) {
    if max_depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_with_ext_recursive(&p, ext, max_depth - 1, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push(p);
        }
    }
}

/// Escanea `sessions/trash` y los almacenes de sesiones de Antigravity, Codex CLI y Claude Code
/// dentro de las últimas `hours` horas y reconstruye chats faltantes en `existing_threads`.
pub fn recover_cli_threads_in(
    app_dir: &Path,
    home_dir: Option<&Path>,
    existing_threads: &[SavedThread],
    hours: u64,
    default_working_dir: &str,
    known_projects: &[String],
) -> CliRecoveryResult {
    let mut res = CliRecoveryResult::default();
    let hours = hours.clamp(1, 720);
    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(hours * 3600))
        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);

    let mut existing_ids: std::collections::HashSet<String> =
        existing_threads.iter().map(|t| t.id.clone()).collect();
    let mut existing_cli: std::collections::HashSet<String> = existing_threads
        .iter()
        .flat_map(|t| t.cli_sessions.iter().flatten().cloned())
        .collect();

    let mut candidates: Vec<(std::time::SystemTime, u8, SavedThread)> = Vec::new();

    // 1. Papelera local de Cockpit (`sessions/trash/*.jsonl`).
    let trash_dir = sessions_trash_dir_in(app_dir);
    if let Ok(rd) = std::fs::read_dir(&trash_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() || p.extension().and_then(|x| x.to_str()) != Some("jsonl") {
                continue;
            }
            let mtime = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            if mtime < cutoff {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if existing_ids.contains(stem) {
                continue;
            }
            let turns = read_session_jsonl(&p);
            if turns.is_empty() {
                continue;
            }
            existing_ids.insert(stem.to_string());
            let mut thread =
                reconstruct_thread_from_turns(stem.to_string(), turns, default_working_dir);
            if !thread.title.starts_with("[Recuperado]") {
                thread.title = format!("[Recuperado] {}", thread.title);
            }
            candidates.push((mtime, 0, thread));
        }
    }

    if let Some(home) = home_dir {
        // 2. Transcripciones de Antigravity.
        let brain = home.join(".gemini").join("antigravity-cli").join("brain");
        if let Ok(rd) = std::fs::read_dir(&brain) {
            let mut agy_files: Vec<(std::time::SystemTime, String, PathBuf)> = rd
                .flatten()
                .filter_map(|e| {
                    let conv_id = e.file_name().to_string_lossy().into_owned();
                    if existing_cli.contains(&conv_id) {
                        return None;
                    }
                    let logs = e.path().join(".system_generated").join("logs");
                    let full = logs.join("transcript_full.jsonl");
                    let tr = if full.is_file() {
                        full
                    } else {
                        logs.join("transcript.jsonl")
                    };
                    let meta = std::fs::metadata(&tr).ok()?;
                    if !meta.is_file() || meta.len() < 4096 {
                        return None;
                    }
                    let mtime = meta.modified().ok()?;
                    if mtime < cutoff {
                        return None;
                    }
                    Some((mtime, conv_id, tr))
                })
                .collect();
            agy_files.sort_by(|a, b| b.0.cmp(&a.0));
            for (mtime, conv_id, tr) in agy_files.into_iter().take(40) {
                if let Some(thread) =
                    parse_agy_transcript_thread(&conv_id, &tr, known_projects, default_working_dir)
                {
                    existing_cli.insert(conv_id);
                    candidates.push((mtime, 1, thread));
                }
            }
        }

        // 3. Sesiones de Codex CLI (`~/.codex/sessions/**/*.jsonl`).
        let codex_dir = home.join(".codex").join("sessions");
        let mut codex_paths = Vec::new();
        collect_files_with_ext_recursive(&codex_dir, "jsonl", 4, &mut codex_paths);
        let mut codex_recent: Vec<(std::time::SystemTime, PathBuf)> = codex_paths
            .into_iter()
            .filter_map(|p| {
                let meta = std::fs::metadata(&p).ok()?;
                if !meta.is_file() || meta.len() < 4096 {
                    return None;
                }
                let mtime = meta.modified().ok()?;
                if mtime < cutoff {
                    return None;
                }
                Some((mtime, p))
            })
            .collect();
        codex_recent.sort_by(|a, b| b.0.cmp(&a.0));
        for (mtime, p) in codex_recent.into_iter().take(25) {
            if let Some((sid, thread)) =
                parse_codex_transcript_thread(&p, known_projects, default_working_dir)
            {
                if existing_cli.insert(sid) {
                    candidates.push((mtime, 2, thread));
                }
            }
        }

        // 4. Sesiones de Claude Code (`~/.claude/projects/*/*.jsonl`).
        let claude_dir = home.join(".claude").join("projects");
        let mut claude_paths = Vec::new();
        collect_files_with_ext_recursive(&claude_dir, "jsonl", 3, &mut claude_paths);
        let mut claude_recent: Vec<(std::time::SystemTime, PathBuf)> = claude_paths
            .into_iter()
            .filter_map(|p| {
                let meta = std::fs::metadata(&p).ok()?;
                if !meta.is_file() || meta.len() < 2048 {
                    return None;
                }
                let mtime = meta.modified().ok()?;
                if mtime < cutoff {
                    return None;
                }
                Some((mtime, p))
            })
            .collect();
        claude_recent.sort_by(|a, b| b.0.cmp(&a.0));
        for (mtime, p) in claude_recent.into_iter().take(20) {
            if let Some((sid, thread)) =
                parse_claude_transcript_thread(&p, known_projects, default_working_dir)
            {
                if existing_cli.insert(sid) {
                    candidates.push((mtime, 3, thread));
                }
            }
        }
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, src, thread) in candidates.into_iter().take(25) {
        match src {
            0 => res.from_trash += 1,
            1 => res.from_agy += 1,
            2 => res.from_codex += 1,
            _ => res.from_claude += 1,
        }
        res.threads.push(thread);
    }
    res
}

/// Recupera hilos perdidos usando los directorios por defecto del sistema actual.
pub fn recover_cli_threads(
    existing_threads: &[SavedThread],
    hours: u64,
    default_working_dir: &str,
    known_projects: &[String],
) -> CliRecoveryResult {
    let home = user_home_dir();
    recover_cli_threads_in(
        &app_data_dir(),
        home.as_deref(),
        existing_threads,
        hours,
        default_working_dir,
        known_projects,
    )
}
