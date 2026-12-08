//! Consultas LSP bajo demanda (`definition`, `references`, `hover`, `diagnostics`) y formateo.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::language::LspLanguage;
use super::pool::{ensure_reaper_started, pool};
use super::session::LspSession;
use super::transport::uri_to_display;

pub(super) fn format_locations(val: &Value, cap: usize) -> Vec<String> {
    let items: Vec<&Value> = match val {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(_) => vec![val],
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for item in items.into_iter().take(cap) {
        let uri = item
            .get("uri")
            .or_else(|| item.get("targetUri"))
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let start = item
            .get("range")
            .or_else(|| item.get("targetSelectionRange"))
            .or_else(|| item.get("targetRange"))
            .and_then(|r| r.get("start"));
        let line = start
            .and_then(|s| s.get("line"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            + 1;
        let col = start
            .and_then(|s| s.get("character"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            + 1;
        if !uri.is_empty() {
            out.push(format!("{}:{line}:{col}", uri_to_display(uri)));
        }
    }
    out
}

fn format_hover(val: &Value) -> String {
    let Some(contents) = val.get("contents") else {
        return String::new();
    };
    if let Some(s) = contents.as_str() {
        return s.trim().to_string();
    }
    if let Some(v) = contents.get("value").and_then(|v| v.as_str()) {
        return v.trim().to_string();
    }
    if let Some(arr) = contents.as_array() {
        return arr
            .iter()
            .filter_map(|item| {
                item.as_str()
                    .or_else(|| item.get("value").and_then(|v| v.as_str()))
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    String::new()
}

/// Ejecuta una consulta LSP bajo demanda (`definition`, `references`, `hover`, `diagnostics`).
/// `line_1based` y `char_1based` usan base 1 por ergonomía para agentes (se convierten a base 0).
pub fn query(
    action: &str,
    workspace_root: &Path,
    file_path: &Path,
    line_1based: u32,
    char_1based: u32,
) -> Result<Value, String> {
    let Some(lang) = LspLanguage::from_path(file_path) else {
        return Err(format!(
            "Extensión no soportada por `cockpit_lsp`: `{}` (soportadas: .luau/.lua, .py, .ts/.js, .rs, .swift, .kt, .go, .c/.cpp, .cs).",
            file_path.display()
        ));
    };
    let root_canon = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    let key = (lang, root_canon.clone());

    let mut guard = pool().lock().unwrap();
    ensure_reaper_started(&mut guard);
    if !guard.sessions.contains_key(&key) {
        let session = LspSession::spawn(lang, &root_canon)?;
        guard.sessions.insert(key.clone(), session);
    }
    let session = guard.sessions.get_mut(&key).unwrap();
    let uri = session.sync_file(file_path)?;
    let line0 = line_1based.saturating_sub(1);
    let char0 = char_1based.saturating_sub(1);

    match action {
        "definition" => {
            let res = session.request(
                "textDocument/definition",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line0, "character": char0 }
                }),
                Duration::from_secs(8),
            )?;
            let locs = format_locations(&res, 15);
            Ok(json!({
                "action": "definition",
                "server": session.server_bin,
                "count": locs.len(),
                "locations": locs,
            }))
        }
        "references" => {
            let res = session.request(
                "textDocument/references",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line0, "character": char0 },
                    "context": { "includeDeclaration": true }
                }),
                Duration::from_secs(10),
            )?;
            let locs = format_locations(&res, 40);
            Ok(json!({
                "action": "references",
                "server": session.server_bin,
                "count": locs.len(),
                "locations": locs,
            }))
        }
        "hover" => {
            let res = session.request(
                "textDocument/hover",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line0, "character": char0 }
                }),
                Duration::from_secs(6),
            )?;
            Ok(json!({
                "action": "hover",
                "server": session.server_bin,
                "hover": format_hover(&res),
            }))
        }
        "diagnostics" => {
            // Espera breve por `publishDiagnostics` tras `didOpen`/`didChange`.
            let shared = Arc::clone(&session.shared);
            let server_bin = session.server_bin.clone();
            drop(guard);
            for _ in 0..12 {
                if shared.lock().unwrap().diagnostics.contains_key(&uri) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
            }
            let raw = shared
                .lock()
                .unwrap()
                .diagnostics
                .get(&uri)
                .cloned()
                .unwrap_or_default();
            let items: Vec<String> = raw
                .iter()
                .take(40)
                .map(|d| {
                    let sev = match d.get("severity").and_then(|v| v.as_u64()).unwrap_or(1) {
                        1 => "ERROR",
                        2 => "WARN",
                        3 => "INFO",
                        _ => "HINT",
                    };
                    let l = d
                        .get("range")
                        .and_then(|r| r.get("start"))
                        .and_then(|s| s.get("line"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0)
                        + 1;
                    let msg = d.get("message").and_then(|v| v.as_str()).unwrap_or("");
                    format!("L{l} [{sev}] {msg}")
                })
                .collect();
            Ok(json!({
                "action": "diagnostics",
                "server": server_bin,
                "count": items.len(),
                "diagnostics": items,
            }))
        }
        other => Err(format!(
            "Acción LSP desconocida `{other}`. Usa: definition, references, hover, diagnostics, status, shutdown."
        )),
    }
}

/// Consulta rápida de diagnósticos (`ERROR`/`WARN`) **solo si ya existe una sesión LSP tibia**
/// para `(lenguaje, workspace_root)`. Nunca arranca servidores en frío ni bloquea el `fs_patch`.
pub fn warm_diagnostics(workspace_root: &Path, file_path: &Path) -> Option<Vec<String>> {
    let lang = LspLanguage::from_path(file_path)?;
    let root_canon = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    let key = (lang, root_canon);

    let (shared, uri) = {
        let mut guard = pool().lock().ok()?;
        let session = guard.sessions.get_mut(&key)?;
        let uri = session.sync_file(file_path).ok()?;
        (Arc::clone(&session.shared), uri)
    };

    for _ in 0..4 {
        if let Ok(st) = shared.lock()
            && st.diagnostics.contains_key(&uri)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(75));
    }

    let raw = shared
        .lock()
        .ok()?
        .diagnostics
        .get(&uri)
        .cloned()
        .unwrap_or_default();
    let items: Vec<String> = raw
        .iter()
        .filter(|d| d.get("severity").and_then(|v| v.as_u64()).unwrap_or(1) <= 2)
        .take(12)
        .map(|d| {
            let sev = match d.get("severity").and_then(|v| v.as_u64()).unwrap_or(1) {
                1 => "ERROR",
                _ => "WARN",
            };
            let l = d
                .get("range")
                .and_then(|r| r.get("start"))
                .and_then(|s| s.get("line"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                + 1;
            let msg = d.get("message").and_then(|v| v.as_str()).unwrap_or("");
            format!("L{l} [{sev}] {msg}")
        })
        .collect();
    (!items.is_empty()).then_some(items)
}
