//! Almacenamiento determinista de desbordamientos (`@spill:<id>`) y recorte cabeza+cola.

use std::path::PathBuf;

fn spill_dir() -> PathBuf {
    crate::skills::app_data_dir().join("spill")
}

/// Resuelve un ticket `@spill:<id>` a la ruta real del archivo de salida persistido.
pub fn resolve_spill_path(ticket: &str) -> Option<PathBuf> {
    let id = ticket.trim().strip_prefix("@spill:")?.trim();
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let path = spill_dir().join(format!("{id}.log"));
    path.is_file().then_some(path)
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Persiste `raw` en el almacén `@spill` y devuelve su identificador `<id>`.
pub fn save_spill_ticket(raw: &str) -> Option<String> {
    let dir = spill_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let hash = fnv1a64(raw.as_bytes());
    let id = format!("s{:08x}", (hash & 0xFFFF_FFFF) as u32);
    let path = dir.join(format!("{id}.log"));
    if !path.is_file() {
        std::fs::write(&path, raw.as_bytes()).ok()?;
    }
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut entries: Vec<(std::time::SystemTime, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let mt = e.metadata().ok()?.modified().ok()?;
                Some((mt, p))
            })
            .collect();
        if entries.len() > 24 {
            entries.sort_by_key(|(mt, _)| *mt);
            let drop_n = entries.len() - 24;
            for (_, old) in entries.into_iter().take(drop_n) {
                let _ = std::fs::remove_file(old);
            }
        }
    }
    Some(id)
}

/// Limita `input` a `max_chars` conservando cabeza + cola y generando un ticket `@spill:<id>`.
pub(super) fn cap_text(input: &str, max_chars: usize) -> String {
    let total = input.chars().count();
    if total <= max_chars {
        return input.to_string();
    }
    let head_len = max_chars * 2 / 3;
    let tail_len = max_chars.saturating_sub(head_len + 80);
    let head: String = input.chars().take(head_len).collect();
    let tail: String = input.chars().skip(total.saturating_sub(tail_len)).collect();
    let omitted = total.saturating_sub(head_len + tail_len);
    let ticket_hint = match save_spill_ticket(input) {
        Some(id) => format!("completo en @spill:{id} · usa fs_read_range(path=\"@spill:{id}\")"),
        None => "solicita salida completa si necesitas más detalle".to_string(),
    };
    format!("{head}\n... [{omitted} chars omitidos; {ticket_hint}]\n{tail}")
}
