//! Persistencia SQLite en `workspace.db` para `chat_relays` y `chat_relay_events`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use crate::workspace_state::workspace_db_path_in;

use super::{
    ChatRelay, ChatRelayEvent, CreateRelaySpec, DEFAULT_STOP_PHRASES, OnCrashPolicy, RelayLeg,
    RelayState, now_unix,
};

pub fn open_relay_db_in(base_dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(base_dir).map_err(|e| e.to_string())?;
    let path = workspace_db_path_in(base_dir);
    let existed = path.exists();
    let conn = Connection::open(&path).map_err(|e| format!("sqlite open: {e}"))?;
    conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;")
        .map_err(|e| format!("sqlite relay pragmas: {e}"))?;
    static INITIALIZED: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    let mut initialized = INITIALIZED.get_or_init(|| Mutex::new(HashSet::new()))
        .lock().unwrap_or_else(|e| e.into_inner());
    if existed && initialized.contains(&path) {
        return Ok(conn);
    }
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE IF NOT EXISTS chat_relays (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             state TEXT NOT NULL,
             thread_a TEXT NOT NULL,
             thread_b TEXT NOT NULL,
             current_leg TEXT NOT NULL,
             round INTEGER NOT NULL DEFAULT 0,
             max_rounds INTEGER NOT NULL DEFAULT 10,
             initial_prompt_a TEXT NOT NULL,
             template_to_a TEXT NOT NULL DEFAULT '{{output}}',
             template_to_b TEXT NOT NULL DEFAULT '{{output}}',
             extract_fenced_tag TEXT,
             last_processed_turn_a TEXT,
             last_processed_turn_b TEXT,
             stop_phrases TEXT NOT NULL DEFAULT '[]',
             max_turn_secs INTEGER NOT NULL DEFAULT 900,
             cooldown_secs INTEGER NOT NULL DEFAULT 2,
             max_consecutive_errors INTEGER NOT NULL DEFAULT 3,
             consecutive_errors INTEGER NOT NULL DEFAULT 0,
             on_crash TEXT NOT NULL DEFAULT 'retry_once',
             notify_thread_id TEXT,
             last_error TEXT,
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_chat_relays_state ON chat_relays(state);
         CREATE TABLE IF NOT EXISTS chat_relay_events (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             relay_id TEXT NOT NULL,
             round INTEGER NOT NULL,
             from_thread TEXT NOT NULL,
             to_thread TEXT NOT NULL,
             source_turn_id TEXT NOT NULL,
             output_hash TEXT NOT NULL,
             status TEXT NOT NULL,
             summary TEXT NOT NULL,
             created_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_chat_relay_events_relay ON chat_relay_events(relay_id, id DESC);",
    )
    .map_err(|e| format!("sqlite relay schema: {e}"))?;
    initialized.insert(path);
    Ok(conn)
}

fn map_relay_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChatRelay> {
    let stop_json: String = r.get(14)?;
    let stop_phrases: Vec<String> = serde_json::from_str(&stop_json).unwrap_or_default();
    Ok(ChatRelay {
        id: r.get(0)?,
        name: r.get(1)?,
        state: RelayState::parse(&r.get::<_, String>(2)?),
        thread_a: r.get(3)?,
        thread_b: r.get(4)?,
        current_leg: RelayLeg::parse(&r.get::<_, String>(5)?),
        round: r.get::<_, i64>(6)?.max(0) as u32,
        max_rounds: r.get::<_, i64>(7)?.max(1) as u32,
        initial_prompt_a: r.get(8)?,
        template_to_a: r.get(9)?,
        template_to_b: r.get(10)?,
        extract_fenced_tag: r.get(11)?,
        last_processed_turn_a: r.get(12)?,
        last_processed_turn_b: r.get(13)?,
        stop_phrases,
        max_turn_secs: r.get::<_, i64>(15)?.max(10) as u64,
        cooldown_secs: r.get::<_, i64>(16)?.max(0) as u64,
        max_consecutive_errors: r.get::<_, i64>(17)?.max(1) as u32,
        consecutive_errors: r.get::<_, i64>(18)?.max(0) as u32,
        on_crash: OnCrashPolicy::parse(&r.get::<_, String>(19)?),
        notify_thread_id: r.get(20)?,
        last_error: r.get(21)?,
        created_at: r.get(22)?,
        updated_at: r.get(23)?,
    })
}

const RELAY_SELECT: &str = "SELECT id, name, state, thread_a, thread_b, current_leg, round, max_rounds,
    initial_prompt_a, template_to_a, template_to_b, extract_fenced_tag,
    last_processed_turn_a, last_processed_turn_b, stop_phrases,
    max_turn_secs, cooldown_secs, max_consecutive_errors, consecutive_errors,
    on_crash, notify_thread_id, last_error, created_at, updated_at
    FROM chat_relays";

pub fn create_relay_in(base_dir: &Path, spec: CreateRelaySpec) -> Result<ChatRelay, String> {
    if spec.thread_a == spec.thread_b {
        return Err("`thread_a` y `thread_b` deben ser hilos distintos.".into());
    }
    let mut conn = open_relay_db_in(base_dir)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;

    // Concurrency lock: forbid two active (running) relays touching the same thread_id.
    let conflict: Option<(String, String)> = tx
        .query_row(
            "SELECT id, name FROM chat_relays
             WHERE state = 'running'
               AND (thread_a IN (?1, ?2) OR thread_b IN (?1, ?2))
             LIMIT 1",
            params![spec.thread_a, spec.thread_b],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some((cid, cname)) = conflict {
        return Err(format!(
            "Conflicto de concurrencia: ya existe un relay activo `{cid}` ({cname}) usando uno de esos threads. Detén o pausa ese relay primero."
        ));
    }

    let now = now_unix();
    let id = format!("relay-{}", orchestrator_core::AgentId::new());
    let name = spec
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Relay {}", &id[6..14.min(id.len())]));
    let stop_phrases = spec.stop_phrases.unwrap_or_else(|| {
        DEFAULT_STOP_PHRASES.iter().map(|s| (*s).to_string()).collect()
    });
    let stop_json = serde_json::to_string(&stop_phrases).unwrap_or_else(|_| "[]".into());
    let relay = ChatRelay {
        id: id.clone(),
        name,
        state: RelayState::Running,
        thread_a: spec.thread_a,
        thread_b: spec.thread_b,
        current_leg: RelayLeg::A,
        round: 0,
        max_rounds: spec.max_rounds.max(1),
        initial_prompt_a: spec.initial_prompt_a,
        template_to_a: spec.template_to_a.unwrap_or_else(|| "{{output}}".into()),
        template_to_b: spec.template_to_b.unwrap_or_else(|| "{{output}}".into()),
        extract_fenced_tag: spec.extract_fenced_tag.filter(|s| !s.trim().is_empty()),
        last_processed_turn_a: None,
        last_processed_turn_b: None,
        stop_phrases,
        max_turn_secs: spec.max_turn_secs.unwrap_or(900).max(30),
        cooldown_secs: spec.cooldown_secs.unwrap_or(2),
        max_consecutive_errors: spec.max_consecutive_errors.unwrap_or(3).max(1),
        consecutive_errors: 0,
        on_crash: spec.on_crash.unwrap_or_default(),
        notify_thread_id: spec.notify_thread_id.filter(|s| !s.trim().is_empty()),
        last_error: None,
        created_at: now,
        updated_at: now,
    };

    tx.execute(
        "INSERT INTO chat_relays (
            id, name, state, thread_a, thread_b, current_leg, round, max_rounds,
            initial_prompt_a, template_to_a, template_to_b, extract_fenced_tag,
            last_processed_turn_a, last_processed_turn_b, stop_phrases,
            max_turn_secs, cooldown_secs, max_consecutive_errors, consecutive_errors,
            on_crash, notify_thread_id, last_error, created_at, updated_at
        ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
        params![
            relay.id, relay.name, relay.state.as_str(), relay.thread_a, relay.thread_b,
            relay.current_leg.as_str(), relay.round as i64, relay.max_rounds as i64,
            relay.initial_prompt_a, relay.template_to_a, relay.template_to_b,
            relay.extract_fenced_tag, relay.last_processed_turn_a, relay.last_processed_turn_b,
            stop_json, relay.max_turn_secs as i64, relay.cooldown_secs as i64,
            relay.max_consecutive_errors as i64, relay.consecutive_errors as i64,
            relay.on_crash.as_str(), relay.notify_thread_id, relay.last_error,
            relay.created_at, relay.updated_at
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(relay)
}

pub fn get_relay_in(base_dir: &Path, relay_id: &str) -> Result<Option<ChatRelay>, String> {
    let conn = open_relay_db_in(base_dir)?;
    conn.query_row(
        &format!("{RELAY_SELECT} WHERE id = ?1"),
        params![relay_id.trim()],
        map_relay_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn list_relays_in(base_dir: &Path, active_only: bool) -> Result<Vec<ChatRelay>, String> {
    let conn = open_relay_db_in(base_dir)?;
    let sql = if active_only {
        format!("{RELAY_SELECT} WHERE state IN ('running','paused') ORDER BY updated_at DESC")
    } else {
        format!("{RELAY_SELECT} ORDER BY updated_at DESC LIMIT 50")
    };
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], map_relay_row)
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

pub fn has_active_relays_in(base_dir: &Path) -> Result<bool, String> {
    let conn = open_relay_db_in(base_dir)?;
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM chat_relays WHERE state IN ('running','paused'))",
        [],
        |row| row.get(0),
    ).map_err(|e| e.to_string())
}

pub fn find_running_relay_for_thread_in(
    base_dir: &Path,
    thread_id: &str,
) -> Result<Option<ChatRelay>, String> {
    let conn = open_relay_db_in(base_dir)?;
    conn.query_row(
        &format!(
            "{RELAY_SELECT} WHERE state = 'running' AND (
                (current_leg = 'A' AND thread_a = ?1) OR (current_leg = 'B' AND thread_b = ?1)
            ) LIMIT 1"
        ),
        params![thread_id],
        map_relay_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn list_events_in(
    base_dir: &Path,
    relay_id: &str,
    limit: usize,
) -> Result<Vec<ChatRelayEvent>, String> {
    let conn = open_relay_db_in(base_dir)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, relay_id, round, from_thread, to_thread, source_turn_id, output_hash, status, summary, created_at
             FROM chat_relay_events WHERE relay_id = ?1 ORDER BY id DESC LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![relay_id.trim(), limit.clamp(1, 200) as i64], |r| {
            Ok(ChatRelayEvent {
                id: r.get(0)?,
                relay_id: r.get(1)?,
                round: r.get::<_, i64>(2)?.max(0) as u32,
                from_thread: r.get(3)?,
                to_thread: r.get(4)?,
                source_turn_id: r.get(5)?,
                output_hash: r.get(6)?,
                status: r.get(7)?,
                summary: r.get(8)?,
                created_at: r.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

pub fn last_event_hash_for_thread_in(
    base_dir: &Path,
    relay_id: &str,
    from_thread: &str,
) -> Result<Option<String>, String> {
    let conn = open_relay_db_in(base_dir)?;
    conn.query_row(
        "SELECT output_hash FROM chat_relay_events
         WHERE relay_id = ?1 AND from_thread = ?2 AND output_hash != ''
         ORDER BY id DESC LIMIT 1",
        params![relay_id, from_thread],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn save_relay_and_event_in(
    base_dir: &Path,
    relay: &ChatRelay,
    from_thread: &str,
    to_thread: &str,
    source_turn_id: &str,
    output_hash: &str,
    event_status: &str,
    summary: &str,
) -> Result<(), String> {
    let mut conn = open_relay_db_in(base_dir)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let now = now_unix();
    tx.execute(
        "UPDATE chat_relays SET
            state = ?1, current_leg = ?2, round = ?3,
            last_processed_turn_a = ?4, last_processed_turn_b = ?5,
            consecutive_errors = ?6, last_error = ?7, updated_at = ?8
         WHERE id = ?9",
        params![
            relay.state.as_str(),
            relay.current_leg.as_str(),
            relay.round as i64,
            relay.last_processed_turn_a,
            relay.last_processed_turn_b,
            relay.consecutive_errors as i64,
            relay.last_error,
            now,
            relay.id,
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO chat_relay_events (
            relay_id, round, from_thread, to_thread, source_turn_id, output_hash, status, summary, created_at
        ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            relay.id,
            relay.round as i64,
            from_thread,
            to_thread,
            source_turn_id,
            output_hash,
            event_status,
            summary,
            now,
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

pub fn set_relay_state_in(
    base_dir: &Path,
    relay_id: &str,
    new_state: RelayState,
    last_error: Option<String>,
) -> Result<ChatRelay, String> {
    let mut conn = open_relay_db_in(base_dir)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let existing = tx
        .query_row(
            &format!("{RELAY_SELECT} WHERE id = ?1"),
            params![relay_id.trim()],
            map_relay_row,
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Relay `{relay_id}` no encontrado."))?;

    if new_state == RelayState::Running {
        let conflict: Option<String> = tx
            .query_row(
                "SELECT id FROM chat_relays
                 WHERE state = 'running' AND id != ?1
                   AND (thread_a IN (?2, ?3) OR thread_b IN (?2, ?3))
                 LIMIT 1",
                params![existing.id, existing.thread_a, existing.thread_b],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(cid) = conflict {
            return Err(format!(
                "No se puede reanudar: otro relay activo `{cid}` ya controla uno de estos threads."
            ));
        }
    }

    let now = now_unix();
    let clear_err = new_state == RelayState::Running && last_error.is_none();
    tx.execute(
        "UPDATE chat_relays SET state = ?1, last_error = ?2, consecutive_errors = CASE WHEN ?3 THEN 0 ELSE consecutive_errors END, updated_at = ?4 WHERE id = ?5",
        params![
            new_state.as_str(),
            if clear_err { None } else { last_error.or(existing.last_error.clone()) },
            clear_err,
            now,
            existing.id,
        ],
    )
    .map_err(|e| e.to_string())?;
    let updated = tx
        .query_row(
            &format!("{RELAY_SELECT} WHERE id = ?1"),
            params![existing.id],
            map_relay_row,
        )
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(updated)
}
