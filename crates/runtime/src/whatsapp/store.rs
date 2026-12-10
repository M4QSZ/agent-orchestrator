//! Base de datos local SQLite + FTS5 para WhatsApp (`cockpit_brain.db`), guardia 24h, borradores y rate-limit.
//!
//! 100% local (`$0`, privacidad total sin SaaS externos, multiplataforma Windows/macOS/Linux).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};

use super::types::{
    InboxSummaryItem, RateLimitStatus, WINDOW_24H_SECS, WaContact, WaDraft, WaMessage,
    Window24hStatus, now_utc_secs, scan_whatsapp_untrusted, wrap_untrusted_text,
};

pub fn default_wa_db_path() -> std::path::PathBuf {
    crate::memory_db::default_db_path()
}

pub fn open_wa_db(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let already_non_empty = std::fs::metadata(path).is_ok_and(|m| m.len() > 0);
    let conn = Connection::open(path)
        .map_err(|e| format!("No se pudo abrir SQLite WhatsApp `{}`: {e}", path.display()))?;
    let _ = conn.busy_timeout(Duration::from_millis(1500));
    static INITIALIZED: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    let set = INITIALIZED.get_or_init(|| Mutex::new(HashSet::new()));
    let needs_init = !already_non_empty
        || set
            .lock()
            .map(|guard| !guard.contains(path))
            .unwrap_or(true);
    if needs_init {
        init_wa_schema(&conn)?;
        if let Ok(mut guard) = set.lock() {
            guard.insert(path.to_path_buf());
        }
    }
    Ok(conn)
}

pub fn init_wa_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA temp_store = MEMORY;

        CREATE TABLE IF NOT EXISTS wa_contacts (
            phone TEXT PRIMARY KEY,
            name TEXT NOT NULL DEFAULT '',
            last_inbound_utc INTEGER NOT NULL DEFAULT 0,
            last_outbound_utc INTEGER NOT NULL DEFAULT 0,
            notes TEXT NOT NULL DEFAULT '',
            tags TEXT NOT NULL DEFAULT '',
            updated_at_utc INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS wa_messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            wa_msg_id TEXT UNIQUE NOT NULL,
            phone TEXT NOT NULL,
            contact_name TEXT NOT NULL DEFAULT '',
            direction TEXT NOT NULL,
            msg_type TEXT NOT NULL DEFAULT 'text',
            body TEXT NOT NULL DEFAULT '',
            transcript TEXT NOT NULL DEFAULT '',
            media_id TEXT NOT NULL DEFAULT '',
            media_path TEXT NOT NULL DEFAULT '',
            mime_type TEXT NOT NULL DEFAULT '',
            timestamp_utc INTEGER NOT NULL,
            tainted INTEGER NOT NULL DEFAULT 0,
            security_flags TEXT NOT NULL DEFAULT '[]',
            status TEXT NOT NULL DEFAULT 'received'
        );
        CREATE INDEX IF NOT EXISTS idx_wa_messages_phone_ts ON wa_messages(phone, timestamp_utc DESC);

        CREATE VIRTUAL TABLE IF NOT EXISTS wa_messages_fts USING fts5(
            phone,
            contact_name,
            body,
            transcript,
            content='wa_messages',
            content_rowid='id',
            tokenize='unicode61 remove_diacritics 2'
        );

        CREATE TRIGGER IF NOT EXISTS wa_messages_ai AFTER INSERT ON wa_messages BEGIN
            INSERT INTO wa_messages_fts(rowid, phone, contact_name, body, transcript)
            VALUES (new.id, new.phone, new.contact_name, new.body, new.transcript);
        END;
        CREATE TRIGGER IF NOT EXISTS wa_messages_ad AFTER DELETE ON wa_messages BEGIN
            INSERT INTO wa_messages_fts(wa_messages_fts, rowid, phone, contact_name, body, transcript)
            VALUES ('delete', old.id, old.phone, old.contact_name, old.body, old.transcript);
        END;
        CREATE TRIGGER IF NOT EXISTS wa_messages_au AFTER UPDATE ON wa_messages BEGIN
            INSERT INTO wa_messages_fts(wa_messages_fts, rowid, phone, contact_name, body, transcript)
            VALUES ('delete', old.id, old.phone, old.contact_name, old.body, old.transcript);
            INSERT INTO wa_messages_fts(rowid, phone, contact_name, body, transcript)
            VALUES (new.id, new.phone, new.contact_name, new.body, new.transcript);
        END;

        CREATE TABLE IF NOT EXISTS wa_drafts (
            draft_id TEXT PRIMARY KEY,
            to_phone TEXT NOT NULL,
            kind TEXT NOT NULL,
            preview TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            requires_template INTEGER NOT NULL DEFAULT 0,
            window_24h_open INTEGER NOT NULL DEFAULT 0,
            created_at_utc INTEGER NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending'
        );

        CREATE TABLE IF NOT EXISTS wa_outbound_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            phone TEXT NOT NULL,
            sent_at_utc INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_wa_outbound_ts ON wa_outbound_log(sent_at_utc DESC);
        "#,
    )
    .map_err(|e| format!("Error inicializando tablas SQLite WhatsApp: {e}"))
}

#[derive(Debug, Clone)]
pub struct NewMessageRecord {
    pub wa_msg_id: String,
    pub phone: String,
    pub contact_name: String,
    pub direction: String,
    pub msg_type: String,
    pub body: String,
    pub transcript: String,
    pub media_id: String,
    pub media_path: String,
    pub mime_type: String,
    pub timestamp_utc: i64,
    pub status: String,
}

/// Inserta (o ignora si ya existía por `wa_msg_id`) un mensaje, actualiza contacto y ejecuta escáner anti-inyección.
pub fn upsert_message(db_path: &Path, rec: &NewMessageRecord) -> Result<(bool, Vec<String>), String> {
    let conn = open_wa_db(db_path)?;
    let now = now_utc_secs();
    let ts = if rec.timestamp_utc > 0 { rec.timestamp_utc } else { now };

    let is_inbound = rec.direction == "in";
    let mut flags = Vec::new();
    if is_inbound {
        let combined = format!("{}\n{}", rec.body, rec.transcript);
        flags = scan_whatsapp_untrusted(&combined);
    }
    let tainted_int: i64 = if !flags.is_empty() { 1 } else { 0 };
    let flags_json = serde_json::to_string(&flags).unwrap_or_else(|_| "[]".into());

    // Actualizar/crear contacto
    let in_ts = if is_inbound { ts } else { 0 };
    let out_ts = if !is_inbound { ts } else { 0 };
    conn.execute(
        r#"
        INSERT INTO wa_contacts(phone, name, last_inbound_utc, last_outbound_utc, updated_at_utc)
        VALUES (?1, ?2, ?3, ?4, ?5)
        ON CONFLICT(phone) DO UPDATE SET
            name = CASE WHEN length(excluded.name) > 0 THEN excluded.name ELSE wa_contacts.name END,
            last_inbound_utc = MAX(wa_contacts.last_inbound_utc, excluded.last_inbound_utc),
            last_outbound_utc = MAX(wa_contacts.last_outbound_utc, excluded.last_outbound_utc),
            updated_at_utc = excluded.updated_at_utc
        "#,
        params![rec.phone, rec.contact_name, in_ts, out_ts, now],
    )
    .map_err(|e| format!("Error actualizando contacto WhatsApp: {e}"))?;

    let inserted = conn
        .execute(
            r#"
            INSERT OR IGNORE INTO wa_messages(
                wa_msg_id, phone, contact_name, direction, msg_type, body, transcript,
                media_id, media_path, mime_type, timestamp_utc, tainted, security_flags, status
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            "#,
            params![
                rec.wa_msg_id,
                rec.phone,
                rec.contact_name,
                rec.direction,
                rec.msg_type,
                rec.body,
                rec.transcript,
                rec.media_id,
                rec.media_path,
                rec.mime_type,
                ts,
                tainted_int,
                flags_json,
                rec.status,
            ],
        )
        .map_err(|e| format!("Error insertando mensaje WhatsApp: {e}"))?
        > 0;

    Ok((inserted, flags))
}

pub fn update_message_status(db_path: &Path, wa_msg_id: &str, status: &str) -> Result<(), String> {
    let conn = open_wa_db(db_path)?;
    conn.execute(
        "UPDATE wa_messages SET status = ?2 WHERE wa_msg_id = ?1",
        params![wa_msg_id, status],
    )
    .map_err(|e| format!("Error actualizando estado WhatsApp: {e}"))?;
    Ok(())
}

pub fn attach_media_and_transcript(
    db_path: &Path,
    media_id: &str,
    media_path: &str,
    transcript: Option<&str>,
) -> Result<Vec<String>, String> {
    let conn = open_wa_db(db_path)?;
    let mut flags = Vec::new();
    if let Some(tr) = transcript {
        flags = scan_whatsapp_untrusted(tr);
        let tainted_int: i64 = if !flags.is_empty() { 1 } else { 0 };
        let flags_json = serde_json::to_string(&flags).unwrap_or_else(|_| "[]".into());
        conn.execute(
            r#"
            UPDATE wa_messages
            SET media_path = ?2,
                transcript = ?3,
                tainted = MAX(tainted, ?4),
                security_flags = CASE WHEN ?4 = 1 THEN ?5 ELSE security_flags END
            WHERE media_id = ?1
            "#,
            params![media_id, media_path, tr, tainted_int, flags_json],
        )
        .map_err(|e| format!("Error guardando transcripción WhatsApp: {e}"))?;
    } else {
        conn.execute(
            "UPDATE wa_messages SET media_path = ?2 WHERE media_id = ?1",
            params![media_id, media_path],
        )
        .map_err(|e| format!("Error guardando ruta media WhatsApp: {e}"))?;
    }
    Ok(flags)
}

pub fn check_24h_window(db_path: &Path, phone: &str, now_utc: i64) -> Result<Window24hStatus, String> {
    let conn = open_wa_db(db_path)?;
    let last_in: i64 = conn
        .query_row(
            "SELECT last_inbound_utc FROM wa_contacts WHERE phone = ?1",
            params![phone],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(0);

    let elapsed = now_utc.saturating_sub(last_in);
    let open = last_in > 0 && elapsed < WINDOW_24H_SECS;
    let hours_remaining = if open {
        ((WINDOW_24H_SECS - elapsed) as f64 / 3600.0 * 10.0).round() / 10.0
    } else {
        0.0
    };
    let note = if open {
        format!(
            "Ventana de atención 24h ABIERTA ({hours_remaining:.1}h restantes): puedes enviar texto libre, medios, botones, listas o Flows."
        )
    } else if last_in == 0 {
        "Sin mensaje entrante registrado de este contacto: Meta exige usar una plantilla aprobada (`send_template`) para iniciar conversación.".into()
    } else {
        "Ventana 24h CERRADA (pasaron >24h desde el último mensaje del cliente): Meta exige usar `send_template` aprobado para evitar rechazo/penalización.".into()
    };

    Ok(Window24hStatus {
        phone: phone.to_string(),
        open,
        last_inbound_utc: last_in,
        hours_remaining,
        requires_template: !open,
        note,
    })
}

pub fn check_rate_limit(db_path: &Path, max_per_hour: u32, now_utc: i64) -> Result<RateLimitStatus, String> {
    let conn = open_wa_db(db_path)?;
    let cutoff = now_utc.saturating_sub(3600);
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM wa_outbound_log WHERE sent_at_utc >= ?1",
            params![cutoff],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let sent = count.max(0) as u32;
    let max_eff = max_per_hour.max(1);
    Ok(RateLimitStatus {
        sent_last_hour: sent,
        max_per_hour: max_eff,
        allowed: sent < max_eff,
    })
}

pub fn record_outbound_send(db_path: &Path, phone: &str, now_utc: i64) -> Result<(), String> {
    let conn = open_wa_db(db_path)?;
    conn.execute(
        "INSERT INTO wa_outbound_log(phone, sent_at_utc) VALUES (?1, ?2)",
        params![phone, now_utc],
    )
    .map_err(|e| e.to_string())?;
    // Purgar logs antiguos (>48h)
    let _ = conn.execute(
        "DELETE FROM wa_outbound_log WHERE sent_at_utc < ?1",
        params![now_utc.saturating_sub(48 * 3600)],
    );
    Ok(())
}

pub fn save_draft(db_path: &Path, draft: &WaDraft) -> Result<(), String> {
    let conn = open_wa_db(db_path)?;
    conn.execute(
        r#"
        INSERT OR REPLACE INTO wa_drafts(
            draft_id, to_phone, kind, preview, payload_json,
            requires_template, window_24h_open, created_at_utc, status
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        "#,
        params![
            draft.draft_id,
            draft.to_phone,
            draft.kind,
            draft.preview,
            draft.payload_json,
            if draft.requires_template { 1 } else { 0 },
            if draft.window_24h_open { 1 } else { 0 },
            draft.created_at_utc,
            draft.status,
        ],
    )
    .map_err(|e| format!("Error guardando borrador WhatsApp: {e}"))?;
    Ok(())
}

pub fn get_draft(db_path: &Path, draft_id: &str) -> Result<Option<WaDraft>, String> {
    let conn = open_wa_db(db_path)?;
    conn.query_row(
        r#"
        SELECT draft_id, to_phone, kind, preview, payload_json,
               requires_template, window_24h_open, created_at_utc, status
        FROM wa_drafts WHERE draft_id = ?1
        "#,
        params![draft_id],
        |r| {
            Ok(WaDraft {
                draft_id: r.get(0)?,
                to_phone: r.get(1)?,
                kind: r.get(2)?,
                preview: r.get(3)?,
                payload_json: r.get(4)?,
                requires_template: r.get::<_, i64>(5)? != 0,
                window_24h_open: r.get::<_, i64>(6)? != 0,
                created_at_utc: r.get(7)?,
                status: r.get(8)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn set_draft_status(db_path: &Path, draft_id: &str, status: &str) -> Result<(), String> {
    let conn = open_wa_db(db_path)?;
    conn.execute(
        "UPDATE wa_drafts SET status = ?2 WHERE draft_id = ?1",
        params![draft_id, status],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn list_drafts(db_path: &Path, only_pending: bool, limit: usize) -> Result<Vec<WaDraft>, String> {
    let conn = open_wa_db(db_path)?;
    let lim = limit.clamp(1, 50) as i64;
    let sql = if only_pending {
        "SELECT draft_id, to_phone, kind, preview, payload_json, requires_template, window_24h_open, created_at_utc, status FROM wa_drafts WHERE status = 'pending' ORDER BY created_at_utc DESC LIMIT ?1"
    } else {
        "SELECT draft_id, to_phone, kind, preview, payload_json, requires_template, window_24h_open, created_at_utc, status FROM wa_drafts ORDER BY created_at_utc DESC LIMIT ?1"
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![lim], |r| {
            Ok(WaDraft {
                draft_id: r.get(0)?,
                to_phone: r.get(1)?,
                kind: r.get(2)?,
                preview: r.get(3)?,
                payload_json: r.get(4)?,
                requires_template: r.get::<_, i64>(5)? != 0,
                window_24h_open: r.get::<_, i64>(6)? != 0,
                created_at_utc: r.get(7)?,
                status: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for item in rows.flatten() {
        out.push(item);
    }
    Ok(out)
}

fn map_msg_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<WaMessage> {
    let flags_raw: String = r.get(13)?;
    let flags: Vec<String> = serde_json::from_str(&flags_raw).unwrap_or_default();
    Ok(WaMessage {
        id: r.get(0)?,
        wa_msg_id: r.get(1)?,
        phone: r.get(2)?,
        contact_name: r.get(3)?,
        direction: r.get(4)?,
        msg_type: r.get(5)?,
        body: r.get(6)?,
        transcript: r.get(7)?,
        media_id: r.get(8)?,
        media_path: r.get(9)?,
        mime_type: r.get(10)?,
        timestamp_utc: r.get(11)?,
        tainted: r.get::<_, i64>(12)? != 0,
        security_flags: flags,
        status: r.get(14)?,
    })
}

pub fn list_inbox(db_path: &Path, limit: usize, now_utc: i64) -> Result<Vec<InboxSummaryItem>, String> {
    let conn = open_wa_db(db_path)?;
    let lim = limit.clamp(1, 50) as i64;
    let mut stmt = conn
        .prepare(
            r#"
            SELECT
                c.phone,
                c.name,
                c.last_inbound_utc,
                (SELECT COUNT(*) FROM wa_messages m WHERE m.phone = c.phone) AS cnt,
                (SELECT MAX(tainted) FROM wa_messages m WHERE m.phone = c.phone) AS any_tainted,
                (SELECT direction FROM wa_messages m WHERE m.phone = c.phone ORDER BY timestamp_utc DESC, id DESC LIMIT 1) AS last_dir,
                (SELECT msg_type FROM wa_messages m WHERE m.phone = c.phone ORDER BY timestamp_utc DESC, id DESC LIMIT 1) AS last_type,
                (SELECT CASE WHEN length(transcript) > 0 THEN '[Voz] ' || transcript ELSE body END FROM wa_messages m WHERE m.phone = c.phone ORDER BY timestamp_utc DESC, id DESC LIMIT 1) AS last_body,
                (SELECT timestamp_utc FROM wa_messages m WHERE m.phone = c.phone ORDER BY timestamp_utc DESC, id DESC LIMIT 1) AS last_ts
            FROM wa_contacts c
            ORDER BY MAX(c.last_inbound_utc, c.last_outbound_utc) DESC
            LIMIT ?1
            "#,
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![lim], |r| {
            let phone: String = r.get(0)?;
            let name: String = r.get(1)?;
            let last_in: i64 = r.get(2)?;
            let cnt: i64 = r.get(3)?;
            let any_tainted: i64 = r.get::<_, Option<i64>>(4)?.unwrap_or(0);
            let last_dir: String = r.get::<_, Option<String>>(5)?.unwrap_or_default();
            let last_type: String = r.get::<_, Option<String>>(6)?.unwrap_or_default();
            let raw_body: String = r.get::<_, Option<String>>(7)?.unwrap_or_default();
            let last_ts: i64 = r.get::<_, Option<i64>>(8)?.unwrap_or(last_in);

            let elapsed = now_utc.saturating_sub(last_in);
            let open = last_in > 0 && elapsed < WINDOW_24H_SECS;
            let hrs = if open {
                ((WINDOW_24H_SECS - elapsed) as f64 / 3600.0 * 10.0).round() / 10.0
            } else {
                0.0
            };
            let snippet: String = raw_body.chars().take(180).collect();
            let preview = if last_dir == "in" {
                wrap_untrusted_text(&snippet, any_tainted != 0)
            } else {
                snippet
            };
            Ok(InboxSummaryItem {
                phone,
                contact_name: name,
                last_direction: last_dir,
                last_msg_type: last_type,
                last_preview_untrusted: preview,
                last_timestamp_utc: last_ts,
                message_count: cnt.max(0) as usize,
                has_tainted_messages: any_tainted != 0,
                window_24h_open: open,
                window_hours_left: hrs,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for item in rows.flatten() {
        out.push(item);
    }
    Ok(out)
}

pub fn read_thread(db_path: &Path, phone: &str, limit: usize) -> Result<Vec<WaMessage>, String> {
    let conn = open_wa_db(db_path)?;
    let lim = limit.clamp(1, 100) as i64;
    let mut stmt = conn
        .prepare(
            r#"
            SELECT id, wa_msg_id, phone, contact_name, direction, msg_type, body, transcript,
                   media_id, media_path, mime_type, timestamp_utc, tainted, security_flags, status
            FROM wa_messages
            WHERE phone = ?1
            ORDER BY timestamp_utc DESC, id DESC
            LIMIT ?2
            "#,
        )
        .map_err(|e| e.to_string())?;
    let mut out: Vec<WaMessage> = stmt
        .query_map(params![phone, lim], map_msg_row)
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    out.reverse();
    // Envuelve mensajes entrantes como datos no confiables
    for m in &mut out {
        if m.direction == "in" {
            if !m.body.is_empty() {
                m.body = wrap_untrusted_text(&m.body, m.tainted);
            }
            if !m.transcript.is_empty() {
                m.transcript = wrap_untrusted_text(&m.transcript, m.tainted);
            }
        }
    }
    Ok(out)
}

fn build_fts_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::trim)
        .filter(|t| t.chars().count() >= 2)
        .take(10)
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" OR "))
    }
}

/// Búsqueda full-text BM25 instantánea (`$0`) en todo el historial local de chats y transcripciones de voz.
pub fn search_messages(
    db_path: &Path,
    query: &str,
    phone_filter: Option<&str>,
    limit: usize,
) -> Result<Vec<WaMessage>, String> {
    let conn = open_wa_db(db_path)?;
    let Some(fts_q) = build_fts_query(query) else {
        return Ok(Vec::new());
    };
    let lim = limit.clamp(1, 50) as i64;
    let mut out: Vec<WaMessage> = if let Some(pf) = phone_filter.filter(|s| !s.trim().is_empty()) {
        let mut stmt = conn
            .prepare(
                r#"
                SELECT m.id, m.wa_msg_id, m.phone, m.contact_name, m.direction, m.msg_type,
                       m.body, m.transcript, m.media_id, m.media_path, m.mime_type,
                       m.timestamp_utc, m.tainted, m.security_flags, m.status
                FROM wa_messages_fts f
                JOIN wa_messages m ON m.id = f.rowid
                WHERE wa_messages_fts MATCH ?1 AND m.phone = ?2
                ORDER BY bm25(wa_messages_fts), m.timestamp_utc DESC
                LIMIT ?3
                "#,
            )
            .map_err(|e| e.to_string())?;
        stmt.query_map(params![fts_q, pf, lim], map_msg_row)
            .map_err(|e| e.to_string())?
            .flatten()
            .collect()
    } else {
        let mut stmt = conn
            .prepare(
                r#"
                SELECT m.id, m.wa_msg_id, m.phone, m.contact_name, m.direction, m.msg_type,
                       m.body, m.transcript, m.media_id, m.media_path, m.mime_type,
                       m.timestamp_utc, m.tainted, m.security_flags, m.status
                FROM wa_messages_fts f
                JOIN wa_messages m ON m.id = f.rowid
                WHERE wa_messages_fts MATCH ?1
                ORDER BY bm25(wa_messages_fts), m.timestamp_utc DESC
                LIMIT ?2
                "#,
            )
            .map_err(|e| e.to_string())?;
        stmt.query_map(params![fts_q, lim], map_msg_row)
            .map_err(|e| e.to_string())?
            .flatten()
            .collect()
    };

    for m in &mut out {
        if m.direction == "in" {
            if !m.body.is_empty() {
                m.body = wrap_untrusted_text(&m.body, m.tainted);
            }
            if !m.transcript.is_empty() {
                m.transcript = wrap_untrusted_text(&m.transcript, m.tainted);
            }
        }
    }
    Ok(out)
}

pub fn upsert_contact_crm(
    db_path: &Path,
    phone: &str,
    name: Option<&str>,
    notes: Option<&str>,
    tags: Option<&str>,
) -> Result<(), String> {
    let conn = open_wa_db(db_path)?;
    let now = now_utc_secs();
    conn.execute(
        r#"
        INSERT INTO wa_contacts(phone, name, notes, tags, updated_at_utc)
        VALUES (?1, COALESCE(?2, ''), COALESCE(?3, ''), COALESCE(?4, ''), ?5)
        ON CONFLICT(phone) DO UPDATE SET
            name = COALESCE(?2, wa_contacts.name),
            notes = COALESCE(?3, wa_contacts.notes),
            tags = COALESCE(?4, wa_contacts.tags),
            updated_at_utc = ?5
        "#,
        params![phone, name, notes, tags, now],
    )
    .map_err(|e| format!("Error guardando contacto CRM: {e}"))?;
    Ok(())
}

pub fn list_contacts(db_path: &Path, limit: usize, now_utc: i64) -> Result<Vec<WaContact>, String> {
    let conn = open_wa_db(db_path)?;
    let lim = limit.clamp(1, 100) as i64;
    let mut stmt = conn
        .prepare(
            r#"
            SELECT c.phone, c.name, c.last_inbound_utc, c.last_outbound_utc, c.notes, c.tags,
                   (SELECT COUNT(*) FROM wa_messages m WHERE m.phone = c.phone) AS cnt
            FROM wa_contacts c
            ORDER BY MAX(c.last_inbound_utc, c.last_outbound_utc, c.updated_at_utc) DESC
            LIMIT ?1
            "#,
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![lim], |r| {
            let last_in: i64 = r.get(2)?;
            let elapsed = now_utc.saturating_sub(last_in);
            let open = last_in > 0 && elapsed < WINDOW_24H_SECS;
            let hrs = if open {
                ((WINDOW_24H_SECS - elapsed) as f64 / 3600.0 * 10.0).round() / 10.0
            } else {
                0.0
            };
            Ok(WaContact {
                phone: r.get(0)?,
                name: r.get(1)?,
                last_inbound_utc: last_in,
                last_outbound_utc: r.get(3)?,
                notes: r.get(4)?,
                tags: r.get(5)?,
                message_count: r.get::<_, i64>(6)?.max(0) as usize,
                window_24h_open: open,
                window_hours_left: hrs,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for item in rows.flatten() {
        out.push(item);
    }
    Ok(out)
}

pub fn db_counts(db_path: &Path) -> (usize, usize, usize) {
    let Ok(conn) = open_wa_db(db_path) else {
        return (0, 0, 0);
    };
    let contacts: i64 = conn
        .query_row("SELECT COUNT(*) FROM wa_contacts", [], |r| r.get(0))
        .unwrap_or(0);
    let messages: i64 = conn
        .query_row("SELECT COUNT(*) FROM wa_messages", [], |r| r.get(0))
        .unwrap_or(0);
    let pending_drafts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM wa_drafts WHERE status = 'pending'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    (
        contacts.max(0) as usize,
        messages.max(0) as usize,
        pending_drafts.max(0) as usize,
    )
}
