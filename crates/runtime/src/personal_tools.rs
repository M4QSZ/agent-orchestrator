//! Herramientas personales chat-first para Modo Simple y uso diario (0 UI bloat, 100% Rust):
//!
//! - **Notas `.md` locales** (`notes/<slug>.md`): crear, añadir, listar, leer y buscar.
//! - **Recordatorios locales persistentes** (`reminders.json`): alta por minutos o fecha/hora, listar y completar.
//! - **Agenda / Calendario** (`agenda.json` offline + Google Calendar API v3 opcional con `COCKPIT_GCAL_ACCESS_TOKEN`).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteMeta {
    pub slug: String,
    pub title: String,
    pub path: String,
    pub updated_at_utc: i64,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderItem {
    pub id: u64,
    pub title: String,
    pub due_at_utc: i64,
    pub done: bool,
    pub created_at_utc: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgendaEvent {
    pub id: String,
    pub title: String,
    pub start: String,
    #[serde(default)]
    pub end: String,
    #[serde(default)]
    pub notes: String,
    pub source: String,
}

fn notes_dir(base: &Path) -> PathBuf {
    base.join("notes")
}

fn reminders_path(base: &Path) -> PathBuf {
    base.join("reminders.json")
}

fn agenda_path(base: &Path) -> PathBuf {
    base.join("agenda.json")
}

fn sanitize_note_slug(raw: &str) -> String {
    let mut s = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !s.is_empty() {
            s.push('-');
            prev_dash = true;
        }
        if s.len() >= 48 {
            break;
        }
    }
    let trimmed = s.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "nota".into()
    } else {
        trimmed
    }
}

pub fn save_note_in(base: &Path, title: &str, body: &str, append: bool) -> Result<NoteMeta, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("`title` es obligatorio para guardar una nota.".into());
    }
    let dir = notes_dir(base);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let slug = sanitize_note_slug(title);
    let path = dir.join(format!("{slug}.md"));
    let now = chrono::Utc::now().timestamp();
    let content = if append && path.is_file() {
        let prev = fs::read_to_string(&path).unwrap_or_default();
        format!("{}\n\n{}", prev.trim_end(), body.trim())
    } else {
        format!("# {title}\n\n{}\n", body.trim())
    };
    atomic_write_bytes(&path, content.as_bytes())?;
    Ok(NoteMeta {
        slug,
        title: title.to_string(),
        path: path.to_string_lossy().into_owned(),
        updated_at_utc: now,
        preview: content.chars().take(160).collect(),
    })
}

pub fn save_note(title: &str, body: &str, append: bool) -> Result<NoteMeta, String> {
    save_note_in(&app_data_dir(), title, body, append)
}

pub fn list_notes_in(base: &Path, query: Option<&str>) -> Vec<NoteMeta> {
    let dir = notes_dir(base);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let q = query.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let mut out = Vec::new();
    for ent in entries.flatten() {
        let p = ent.path();
        if p.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        if let Some(ref needle) = q
            && !raw.to_ascii_lowercase().contains(needle)
            && !p.to_string_lossy().to_ascii_lowercase().contains(needle)
        {
            continue;
        }
        let title = raw
            .lines()
            .find(|l| l.trim_start().starts_with('#'))
            .map(|l| l.trim_start_matches('#').trim().to_string())
            .unwrap_or_else(|| {
                p.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("nota")
                    .to_string()
            });
        let updated = ent
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.push(NoteMeta {
            slug: p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string(),
            title,
            path: p.to_string_lossy().into_owned(),
            updated_at_utc: updated,
            preview: raw.chars().take(160).collect(),
        });
    }
    out.sort_by(|a, b| b.updated_at_utc.cmp(&a.updated_at_utc));
    out
}

pub fn list_notes(query: Option<&str>) -> Vec<NoteMeta> {
    list_notes_in(&app_data_dir(), query)
}

pub fn read_note_in(base: &Path, slug_or_title: &str) -> Result<String, String> {
    let slug = sanitize_note_slug(slug_or_title);
    let path = notes_dir(base).join(format!("{slug}.md"));
    fs::read_to_string(&path).map_err(|e| format!("Nota `{slug}` no encontrada: {e}"))
}

pub fn read_note(slug_or_title: &str) -> Result<String, String> {
    read_note_in(&app_data_dir(), slug_or_title)
}

pub fn load_reminders_in(base: &Path) -> Vec<ReminderItem> {
    let Ok(raw) = fs::read_to_string(reminders_path(base)) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn add_reminder_in(base: &Path, title: &str, in_minutes: i64) -> Result<ReminderItem, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("`title` es obligatorio para el recordatorio.".into());
    }
    let mut list = load_reminders_in(base);
    let next_id = list.iter().map(|r| r.id).max().unwrap_or(0) + 1;
    let now = chrono::Utc::now().timestamp();
    let item = ReminderItem {
        id: next_id,
        title: title.to_string(),
        due_at_utc: now + in_minutes.max(1) * 60,
        done: false,
        created_at_utc: now,
    };
    list.push(item.clone());
    let bytes = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
    atomic_write_bytes(&reminders_path(base), &bytes)?;
    Ok(item)
}

pub fn add_reminder(title: &str, in_minutes: i64) -> Result<ReminderItem, String> {
    add_reminder_in(&app_data_dir(), title, in_minutes)
}

pub fn list_reminders(include_done: bool) -> Vec<ReminderItem> {
    let mut items = load_reminders_in(&app_data_dir());
    if !include_done {
        items.retain(|r| !r.done);
    }
    items.sort_by_key(|r| r.due_at_utc);
    items
}

pub fn complete_reminder_in(base: &Path, id: u64) -> Result<bool, String> {
    let mut list = load_reminders_in(base);
    let Some(slot) = list.iter_mut().find(|r| r.id == id) else {
        return Ok(false);
    };
    slot.done = true;
    let bytes = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
    atomic_write_bytes(&reminders_path(base), &bytes)?;
    Ok(true)
}

pub fn complete_reminder(id: u64) -> Result<bool, String> {
    complete_reminder_in(&app_data_dir(), id)
}

pub fn load_local_agenda_in(base: &Path) -> Vec<AgendaEvent> {
    let Ok(raw) = fs::read_to_string(agenda_path(base)) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn add_agenda_event_in(
    base: &Path,
    title: &str,
    start: &str,
    end: &str,
    notes: &str,
) -> Result<AgendaEvent, String> {
    let title = title.trim();
    let start = start.trim();
    if title.is_empty() || start.is_empty() {
        return Err("`title` y `start` (ej. `2026-11-27 15:00`) son obligatorios.".into());
    }
    let mut events = load_local_agenda_in(base);
    let ev = AgendaEvent {
        id: format!("local-{}", chrono::Utc::now().timestamp_millis()),
        title: title.to_string(),
        start: start.to_string(),
        end: end.trim().to_string(),
        notes: notes.trim().to_string(),
        source: "local".into(),
    };
    events.push(ev.clone());
    let bytes = serde_json::to_vec_pretty(&events).map_err(|e| e.to_string())?;
    atomic_write_bytes(&agenda_path(base), &bytes)?;
    Ok(ev)
}

/// Lista eventos combinados: agenda local offline + Google Calendar API v3 si existe `COCKPIT_GCAL_ACCESS_TOKEN`.
pub fn list_calendar_events(days_ahead: u64) -> Value {
    let mut events = load_local_agenda_in(&app_data_dir());
    let mut gcal_status = "offline (define COCKPIT_GCAL_ACCESS_TOKEN para sincronizar Google Calendar)".to_string();

    if let Ok(token) = std::env::var("COCKPIT_GCAL_ACCESS_TOKEN")
        .or_else(|_| std::env::var("GOOGLE_CALENDAR_TOKEN"))
        && !token.trim().is_empty()
    {
        let now = chrono::Utc::now();
        let time_min = now.to_rfc3339();
        let time_max = (now + chrono::Duration::days(days_ahead.clamp(1, 30) as i64)).to_rfc3339();
        let url = format!(
            "https://www.googleapis.com/calendar/v3/calendars/primary/events?singleEvents=true&orderBy=startTime&maxResults=15&timeMin={}&timeMax={}",
            url_encode_basic(&time_min),
            url_encode_basic(&time_max)
        );
        let bearer = format!("Bearer {}", token.trim());
        match crate::http_client::get_text(
            &url,
            &[("Authorization", bearer.as_str()), ("Accept", "application/json")],
            8,
            256 * 1024,
            false,
            None,
        ) {
            Ok(raw) => {
                if let Ok(val) = serde_json::from_str::<Value>(&raw)
                    && let Some(items) = val.get("items").and_then(Value::as_array)
                {
                    gcal_status = format!("connected ({} eventos)", items.len());
                    for it in items {
                        let summary = it.get("summary").and_then(Value::as_str).unwrap_or("(Sin título)");
                        let desc = it.get("description").and_then(Value::as_str).unwrap_or("");
                        let start = it
                            .get("start")
                            .and_then(|s| s.get("dateTime").or_else(|| s.get("date")))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let end = it
                            .get("end")
                            .and_then(|s| s.get("dateTime").or_else(|| s.get("date")))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let safe_notes = if desc.trim().is_empty() {
                            String::new()
                        } else {
                            crate::hooks::sanitize_and_fence_untrusted("google_calendar", desc).fenced
                        };
                        events.push(AgendaEvent {
                            id: it.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                            title: summary.to_string(),
                            start: start.to_string(),
                            end: end.to_string(),
                            notes: safe_notes,
                            source: "google_calendar".into(),
                        });
                    }
                }
            }
            Err(e) => {
                gcal_status = format!("error consultando Google Calendar: {e}");
            }
        }
    }

    events.sort_by(|a, b| a.start.cmp(&b.start));
    json!({
        "google_calendar": gcal_status,
        "events": events,
    })
}

fn url_encode_basic(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manages_notes_reminders_and_local_agenda() {
        let dir = std::env::temp_dir().join(format!("cockpit_personal_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let n = save_note_in(&dir, "Lista Compras", "- Café\n- Leche", false).unwrap();
        save_note_in(&dir, "Lista Compras", "- Pan", true).unwrap();
        let body = read_note_in(&dir, &n.slug).unwrap();
        assert!(body.contains("Café") && body.contains("Pan"));
        assert_eq!(list_notes_in(&dir, Some("leche")).len(), 1);

        let rem = add_reminder_in(&dir, "Llamar al médico", 30).unwrap();
        assert!(!rem.done);
        assert!(complete_reminder_in(&dir, rem.id).unwrap());

        let ev = add_agenda_event_in(&dir, "Reunión equipo", "2026-11-27 10:00", "11:00", "Zoom").unwrap();
        assert_eq!(ev.source, "local");
        assert_eq!(load_local_agenda_in(&dir).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
