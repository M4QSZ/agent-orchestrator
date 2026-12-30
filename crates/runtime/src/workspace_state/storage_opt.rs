//! Compresión sin pérdida (gzip) para respaldos de sesiones y podas extra de cachés efímeros.

use std::borrow::Cow;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::cleanup::cap_jsonl_lines;
use super::io::{atomic_write_bytes_inner, sessions_dir_in, sessions_trash_dir_in};

/// Comprime bytes con gzip rápido (`flate2`) cuando reduce el tamaño en disco.
pub(super) fn gzip_bytes(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() < 128 {
        return None;
    }
    let mut out = Vec::with_capacity(raw.len() / 3 + 32);
    let mut enc = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
    enc.write_all(raw).ok()?;
    enc.finish().ok()?;
    (out.len() + 16 < raw.len()).then_some(out)
}

/// Devuelve `true` si el búfer comienza con la cabecera mágica gzip (`0x1f 0x8b`).
#[inline]
pub(super) fn is_gzip(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b
}

/// Descomprime transparentemente si `bytes` es gzip; si es texto plano lo presta sin copiar.
pub(super) fn maybe_gunzip_bytes(bytes: &[u8]) -> Cow<'_, [u8]> {
    if !is_gzip(bytes) {
        return Cow::Borrowed(bytes);
    }
    let mut dec = flate2::read::GzDecoder::new(bytes);
    let mut out = Vec::with_capacity(bytes.len().saturating_mul(3));
    match dec.read_to_end(&mut out) {
        Ok(_) if !out.is_empty() => Cow::Owned(out),
        _ => Cow::Borrowed(bytes),
    }
}

/// Escribe un respaldo JSONL comprimido (gzip cuando ahorra espacio) de forma atómica.
pub(super) fn write_compressed_jsonl_backup(
    path: &Path,
    raw_jsonl: &[u8],
    durable: bool,
) -> Result<(), String> {
    if let Some(gz) = gzip_bytes(raw_jsonl) {
        atomic_write_bytes_inner(path, &gz, durable)
    } else {
        atomic_write_bytes_inner(path, raw_jsonl, durable)
    }
}

fn compress_file_in_place(path: &Path) -> bool {
    let Ok(raw) = std::fs::read(path) else {
        return false;
    };
    if raw.len() < 512 || is_gzip(&raw) {
        return false;
    }
    let Some(gz) = gzip_bytes(&raw) else {
        return false;
    };
    atomic_write_bytes_inner(path, &gz, false).is_ok()
}

/// Comprime respaldos `.jsonl.bak` y papelera `sessions/trash/*.jsonl` heredados sin comprimir.
pub(super) fn compress_legacy_session_backups_in(base_dir: &Path) -> usize {
    let mut count = 0usize;
    let sdir = sessions_dir_in(base_dir);
    for entry in std::fs::read_dir(&sdir).into_iter().flatten().flatten() {
        let p = entry.path();
        if p.is_file()
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".jsonl.bak"))
            && compress_file_in_place(&p)
        {
            count += 1;
        }
    }
    let trash = sessions_trash_dir_in(base_dir);
    for entry in std::fs::read_dir(&trash).into_iter().flatten().flatten() {
        let p = entry.path();
        if p.is_file()
            && p.extension().is_some_and(|e| e == "jsonl")
            && compress_file_in_place(&p)
        {
            count += 1;
        }
    }
    count
}

fn prune_dir_older_than(dir: &Path, max_age_secs: u64) -> usize {
    let Some(cutoff) = SystemTime::now().checked_sub(Duration::from_secs(max_age_secs)) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = entry.path();
        if let Ok(m) = entry.metadata()
            && m.is_file()
            && m.modified().is_ok_and(|t| t < cutoff)
            && std::fs::remove_file(&p).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn prune_matching_keeping_newest(
    dir: &Path,
    predicate: impl Fn(&str) -> bool,
    keep_newest: usize,
    max_age_secs: u64,
    hard_cap: usize,
) -> usize {
    let cutoff = SystemTime::now().checked_sub(Duration::from_secs(max_age_secs));
    let mut items: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if !m.is_file() {
                return None;
            }
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            predicate(&name).then(|| (m.modified().unwrap_or(UNIX_EPOCH), e.path()))
        })
        .collect();
    items.sort_by(|a, b| b.0.cmp(&a.0));
    let mut removed = 0usize;
    for (idx, (mtime, path)) in items.into_iter().enumerate() {
        let over_hard = idx >= hard_cap;
        let expired = idx >= keep_newest && cutoff.is_some_and(|c| mtime < c);
        if (over_hard || expired) && std::fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Limpia cachés y logs secundarios sin acotar (`tmp_prompts`, `spill`, `traces`, `code_graph_*`,
/// `peer_mirrors`, `*-swap.log`, `telemetry.jsonl`, `remote_audit.jsonl`, `bg_delegates`).
pub(super) fn prune_extra_caches_in(app_dir: &Path, low_disk: bool) -> usize {
    let short_age = if low_disk { 6 * 3600 } else { 24 * 3600 };
    let mut removed = 0usize;
    removed += prune_dir_older_than(&app_dir.join("tmp_prompts"), short_age);
    removed += prune_dir_older_than(&app_dir.join("spill"), short_age);
    removed += prune_dir_older_than(&app_dir.join("traces"), 7 * 86_400);
    removed += prune_dir_older_than(&app_dir.join("peer_mirrors"), 14 * 86_400);
    removed += prune_matching_keeping_newest(
        app_dir,
        |n| n.starts_with("code_graph_") && n.ends_with(".json"),
        8,
        3 * 86_400,
        16,
    );
    removed += prune_matching_keeping_newest(
        app_dir,
        |n| matches!(n, "swap-latest.log" | "rename-swap.log" | "recover-swap.log"),
        0,
        7 * 86_400,
        0,
    );
    removed += prune_matching_keeping_newest(
        &app_dir.join("bg_delegates"),
        |n| n.ends_with(".json"),
        16,
        short_age,
        32,
    );
    let _ = cap_jsonl_lines(&app_dir.join("telemetry.jsonl"), 512 * 1024, 2_500);
    let _ = cap_jsonl_lines(&app_dir.join("remote_audit.jsonl"), 256 * 1024, 800);
    removed
}
