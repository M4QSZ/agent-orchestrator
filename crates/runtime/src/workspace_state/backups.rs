//! Lectura de sesiones JSONL, reconstrucción de hilos huérfanos, rotación de respaldos y papelera.

use std::path::{Path, PathBuf};

use chrono::Utc;
use orchestrator_core::AgentKind;

use super::io::{
    atomic_write_bytes_inner, backups_dir_in, session_jsonl_bak_path_in, session_jsonl_path_in,
    session_jsonl_restore_path_in, sessions_trash_dir_in, truncate_chars_in_place,
    workspace_index_bak_path_in,
};
use super::types::{SavedThread, SavedTurn, SavedUsageTotals};

pub(super) fn parse_session_jsonl_str(raw: &str) -> Vec<SavedTurn> {
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<SavedTurn>(l).ok())
        .collect()
}

pub(super) fn read_session_jsonl(path: &Path) -> Vec<SavedTurn> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_session_jsonl_str(&raw)
}

pub(super) fn serialize_turns_jsonl(turns: &[SavedTurn]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(turns.len() * 256);
    for turn in turns {
        if let Ok(line) = serde_json::to_string(turn) {
            buf.extend_from_slice(line.as_bytes());
            buf.push(b'\n');
        }
    }
    buf
}

fn quarantine_corrupt_session(base_dir: &Path, thread_id: &str, src: &Path) {
    let cdir = backups_dir_in(base_dir).join("sessions-corrupt");
    if std::fs::create_dir_all(&cdir).is_ok() {
        let safe: String = thread_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let ts = Utc::now().timestamp();
        let _ = std::fs::copy(src, cdir.join(format!("{safe}.{ts}.jsonl")));
    }
}

fn count_jsonl_turn_lines(raw: &str) -> usize {
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.starts_with('{') && l.ends_with('}'))
        .count()
}

fn count_jsonl_turn_lines_in_file(path: &Path) -> usize {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return 0;
    };
    count_jsonl_turn_lines(&raw)
}

/// Respalda el `sessions/<id>.jsonl` previo válido en `sessions/<id>.jsonl.bak` antes de
/// reescribir y veta sobreescrituras destructivas (`new_turns_len == 0` sobre un hilo con turnos).
/// Devuelve `true` si se permite escribir el nuevo contenido; `false` si se vetó un borrado vacío.
pub(super) fn rotate_session_jsonl_backup(
    base_dir: &Path,
    thread_id: &str,
    new_bytes: &[u8],
    new_turns_len: usize,
    durable: bool,
) -> bool {
    let spath = session_jsonl_path_in(base_dir, thread_id);
    let bak_path = session_jsonl_bak_path_in(base_dir, thread_id);
    let Ok(prev_bytes) = std::fs::read(&spath) else {
        if new_turns_len == 0 && bak_path.is_file() && count_jsonl_turn_lines_in_file(&bak_path) > 0 {
            return false;
        }
        return true;
    };
    if prev_bytes.is_empty() {
        if new_turns_len == 0 && bak_path.is_file() && count_jsonl_turn_lines_in_file(&bak_path) > 0 {
            return false;
        }
        return true;
    }
    let prev_turns_len = std::str::from_utf8(&prev_bytes)
        .map(count_jsonl_turn_lines)
        .unwrap_or(0);
    if prev_turns_len == 0 {
        // El archivo en disco estaba corrupto (p. ej. ceros tras apagón): poner en cuarentena
        // sin pisar un `.jsonl.bak` bueno.
        quarantine_corrupt_session(base_dir, thread_id, &spath);
        if new_turns_len == 0 && bak_path.is_file() && count_jsonl_turn_lines_in_file(&bak_path) > 0 {
            return false;
        }
        return true;
    }
    // Guardia anti-borrado: nunca pisar una transcripción válida con 0 turnos.
    if new_turns_len == 0 {
        if !bak_path.is_file() || count_jsonl_turn_lines_in_file(&bak_path) < prev_turns_len {
            let _ = atomic_write_bytes_inner(&bak_path, &prev_bytes, true);
        }
        return false;
    }
    // Si el tamaño cayó drásticamente, guardar copia fechada en `backups/sessions-shrink/`.
    if prev_turns_len >= 4 && new_turns_len < prev_turns_len / 2 {
        let sdir = backups_dir_in(base_dir).join("sessions-shrink");
        if std::fs::create_dir_all(&sdir).is_ok() {
            let safe: String = thread_id
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .collect();
            let ts = Utc::now().timestamp();
            let _ = atomic_write_bytes_inner(
                &sdir.join(format!("{safe}-{ts}.jsonl")),
                &prev_bytes,
                true,
            );
        }
    }
    if prev_bytes != new_bytes {
        let same_bak = std::fs::metadata(&bak_path)
            .map(|m| m.len() == prev_bytes.len() as u64)
            .unwrap_or(false)
            && std::fs::read(&bak_path).is_ok_and(|existing| existing == prev_bytes);
        if !same_bak {
            let _ = atomic_write_bytes_inner(&bak_path, &prev_bytes, durable);
        }
    }
    true
}

/// Garantiza que exista `sessions/<id>.jsonl.bak` antes de un append-only si aún no existe.
pub(super) fn ensure_session_jsonl_backup_exists(base_dir: &Path, thread_id: &str) {
    let spath = session_jsonl_path_in(base_dir, thread_id);
    let bak_path = session_jsonl_bak_path_in(base_dir, thread_id);
    if bak_path.is_file() {
        return;
    }
    if let Ok(bytes) = std::fs::read(&spath)
        && !bytes.is_empty()
        && std::str::from_utf8(&bytes).is_ok_and(|s| count_jsonl_turn_lines(s) > 0)
    {
        let _ = atomic_write_bytes_inner(&bak_path, &bytes, true);
    }
}

fn turn_dedup_key(turn: &SavedTurn) -> (bool, String) {
    let raw = if turn.is_user {
        &turn.user_text
    } else {
        &turn.markdown_text
    };
    let norm: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect();
    (turn.is_user, norm)
}

/// Lee los turnos de un hilo con recuperación automática multinivel:
/// 1. Si existe `sessions/<id>.jsonl.restore`, fusiona sus turnos con los turnos en vivo más
///    recientes de `sessions/<id>.jsonl`, persiste el resultado durablemente y borra `.restore`.
/// 2. Si `sessions/<id>.jsonl` está vacío o corrupto (p. ej. ceros NTFS tras apagón), pone el
///    archivo dañado en cuarentena y restaura automáticamente desde `sessions/<id>.jsonl.bak`.
pub(super) fn read_session_jsonl_safe(base_dir: &Path, thread_id: &str) -> Vec<SavedTurn> {
    let spath = session_jsonl_path_in(base_dir, thread_id);
    let bak_path = session_jsonl_bak_path_in(base_dir, thread_id);
    let restore_path = session_jsonl_restore_path_in(base_dir, thread_id);

    if restore_path.is_file() {
        let mut restored = read_session_jsonl(&restore_path);
        if !restored.is_empty() {
            let live = read_session_jsonl(&spath);
            let tail_start = restored.len().saturating_sub(12);
            let mut seen_tail: std::collections::HashSet<(bool, String)> = restored[tail_start..]
                .iter()
                .map(turn_dedup_key)
                .collect();
            for mut lt in live {
                let key = turn_dedup_key(&lt);
                if key.1.is_empty() || seen_tail.contains(&key) {
                    continue;
                }
                seen_tail.insert(key);
                lt.was_active = false;
                restored.push(lt);
            }
            for (ix, t) in restored.iter_mut().enumerate() {
                t.id = ix + 1;
            }
            let merged_bytes = serialize_turns_jsonl(&restored);
            let _ = atomic_write_bytes_inner(&spath, &merged_bytes, true);
            let _ = atomic_write_bytes_inner(&bak_path, &merged_bytes, true);
            let _ = std::fs::remove_file(&restore_path);
            return restored;
        }
        let _ = std::fs::remove_file(&restore_path);
    }

    let main_turns = read_session_jsonl(&spath);
    if !main_turns.is_empty() {
        return main_turns;
    }

    if spath.is_file()
        && std::fs::metadata(&spath)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
    {
        quarantine_corrupt_session(base_dir, thread_id, &spath);
    }

    let bak_turns = read_session_jsonl(&bak_path);
    if !bak_turns.is_empty() {
        let bytes = serialize_turns_jsonl(&bak_turns);
        let _ = atomic_write_bytes_inner(&spath, &bytes, true);
        return bak_turns;
    }

    Vec::new()
}

pub(super) fn clean_title_snippet(text: &str, max_chars: usize) -> String {
    let one_line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s = one_line.trim().to_string();
    truncate_chars_in_place(&mut s, max_chars);
    if s.is_empty() {
        "Chat recuperado".to_string()
    } else {
        s
    }
}

pub(super) fn reconstruct_thread_from_turns(
    id: String,
    turns: Vec<SavedTurn>,
    fallback_dir: &str,
) -> SavedThread {
    let working_dir = turns
        .iter()
        .rev()
        .find(|t| !t.working_dir.trim().is_empty())
        .map(|t| t.working_dir.clone())
        .unwrap_or_else(|| fallback_dir.to_string());
    let (last_kind, last_model_label) = turns
        .iter()
        .rev()
        .find(|t| !t.is_user && !t.model_label.trim().is_empty())
        .or_else(|| turns.last())
        .map(|t| (t.kind, t.model_label.clone()))
        .unwrap_or((AgentKind::Antigravity, "Recuperado".to_string()));
    let title = turns
        .iter()
        .find(|t| t.is_user && !t.user_text.trim().is_empty())
        .map(|t| clean_title_snippet(&t.user_text, 54))
        .unwrap_or_else(|| format!("Chat recuperado ({})", &id[..id.len().min(8)]));
    let mut usage = SavedUsageTotals::default();
    for t in &turns {
        usage.input = usage.input.saturating_add(t.usage.input);
        usage.output = usage.output.saturating_add(t.usage.output);
        usage.cache = usage.cache.saturating_add(t.usage.cache);
        usage.thinking = usage.thinking.saturating_add(t.usage.thinking);
        usage.cost += t.usage.cost;
        usage.has_cost |= t.usage.has_cost;
        usage.turns = usage.turns.saturating_add(t.usage.turns);
    }
    SavedThread {
        id,
        title,
        working_dir,
        last_kind,
        last_model_label,
        model_selection: None,
        permission_profile: None,
        cli_sessions: [None, None, None, None],
        cli_synced_turns: [0; 4],
        cli_epoch_start: [0; 4],
        cli_epoch_lean: [false; 4],
        compact_pending: false,
        draft_text: String::new(),
        queue_paused: false,
        queued_prompts: Vec::new(),
        auto_resume_at: None,
        auto_resume_prompt: None,
        usage,
        pinned: false,
        archived: false,
        archived_at: None,
        trashed_at: None,
        is_assistant_bot: false,
        assistant_context: None,
        pinned_rules: Vec::new(),
        pinned_skills: Vec::new(),
        muted_skills: Vec::new(),
        worktree: None,
        action_plan: None,
        action_plan_collapsed: false,
        persistent_mode: None,
        marathon: None,
        compaction_anchor: None,
        epoch_base_sha: None,
        attention_dismissed_turns: None,
        turns,
    }
}

/// Caché en memoria del último `workspace_index.json` persistido para evitar releer y
/// deserializar el índice completo en cada rotación de respaldos.
#[derive(Default)]
pub(super) struct IndexBackupCache {
    pub last_bytes: Option<Vec<u8>>,
    pub last_thread_count: Option<usize>,
    pub last_periodic_at: Option<std::time::Instant>,
}

#[derive(serde::Deserialize)]
struct IndexThreadCountOnly {
    #[serde(default)]
    threads: Vec<serde::de::IgnoredAny>,
}

#[allow(dead_code)]
pub(super) fn rotate_index_backups(
    base_dir: &Path,
    new_bytes: &[u8],
    new_thread_count: usize,
    durable: bool,
) {
    rotate_index_backups_cached(base_dir, new_bytes, new_thread_count, durable, None);
}

pub(super) fn rotate_index_backups_cached(
    base_dir: &Path,
    new_bytes: &[u8],
    new_thread_count: usize,
    durable: bool,
    mut cache: Option<&mut IndexBackupCache>,
) {
    let owned_prev: Vec<u8>;
    let (prev_bytes, prev_thread_count): (&[u8], usize) =
        if let Some(c) = cache.as_deref()
            && let (Some(bytes), Some(count)) = (c.last_bytes.as_deref(), c.last_thread_count)
        {
            if bytes.is_empty() || bytes == new_bytes {
                return;
            }
            (bytes, count)
        } else {
            let index_path = base_dir.join("workspace_index.json");
            let Ok(bytes) = std::fs::read(&index_path) else {
                return;
            };
            if bytes.is_empty() || bytes == new_bytes {
                return;
            }
            let Ok(meta) = serde_json::from_slice::<IndexThreadCountOnly>(&bytes) else {
                return;
            };
            let count = meta.threads.len();
            owned_prev = bytes;
            (&owned_prev, count)
        };

    // Mantener siempre el último índice válido conocido en `workspace_index.json.bak`.
    let bak_path = workspace_index_bak_path_in(base_dir);
    let _ = atomic_write_bytes_inner(&bak_path, prev_bytes, durable);

    // Conservar hasta 15 instantáneas con marca de tiempo en `backups/`.
    let bdir = backups_dir_in(base_dir);
    let ts = Utc::now().timestamp();
    let shrunk = prev_thread_count > new_thread_count;
    let changed_count = prev_thread_count != new_thread_count;

    let need_periodic = if shrunk || changed_count {
        true
    } else if let Some(at) = cache.as_deref().and_then(|c| c.last_periodic_at) {
        at.elapsed() >= std::time::Duration::from_secs(600)
    } else {
        let latest_mtime = std::fs::read_dir(&bdir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with("workspace_index-") && (n.ends_with(".json") || n.ends_with(".json.gz"))
            })
            .filter_map(|e| e.metadata().ok()?.modified().ok())
            .max();
        match latest_mtime {
            Some(m) => m
                .elapsed()
                .map(|d| d >= std::time::Duration::from_secs(600))
                .unwrap_or(true),
            None => true,
        }
    };

    if need_periodic && std::fs::create_dir_all(&bdir).is_ok() {
        let fname = if shrunk {
            format!("workspace_index-shrink-{ts}.json.gz")
        } else {
            format!("workspace_index-{ts}.json.gz")
        };
        let mut gz_buf = Vec::with_capacity(prev_bytes.len() / 4 + 64);
        let compressed = {
            use std::io::Write as _;
            let mut enc = flate2::write::GzEncoder::new(&mut gz_buf, flate2::Compression::fast());
            enc.write_all(prev_bytes).is_ok() && enc.finish().is_ok()
        };
        if compressed {
            let _ = atomic_write_bytes_inner(&bdir.join(fname), &gz_buf, durable);
        } else {
            let fallback_name = fname.trim_end_matches(".gz");
            let _ = atomic_write_bytes_inner(&bdir.join(fallback_name), prev_bytes, durable);
        }
        if let Some(c) = cache.as_deref_mut() {
            c.last_periodic_at = Some(std::time::Instant::now());
        }
        prune_old_index_backups(&bdir, 15);
    }
}

pub(super) fn prune_old_index_backups(bdir: &Path, keep_newest: usize) {
    let Ok(rd) = std::fs::read_dir(bdir) else {
        return;
    };
    let mut snaps: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("workspace_index-")
                || (!name.ends_with(".json") && !name.ends_with(".json.gz"))
            {
                return None;
            }
            let mtime = e.metadata().ok()?.modified().ok()?;
            Some((mtime, e.path()))
        })
        .collect();
    snaps.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in snaps.into_iter().skip(keep_newest) {
        let _ = std::fs::remove_file(path);
    }
}

pub(super) fn move_session_to_trash(base_dir: &Path, src: &Path) {
    let trash_dir = sessions_trash_dir_in(base_dir);
    let Some(fname) = src.file_name() else {
        return;
    };
    if std::fs::create_dir_all(&trash_dir).is_err() {
        return;
    }
    let dst = trash_dir.join(fname);
    if std::fs::rename(src, &dst).is_err() {
        if std::fs::copy(src, &dst).is_ok() {
            let _ = std::fs::remove_file(src);
        }
    }
}
