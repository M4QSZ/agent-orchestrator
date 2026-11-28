//! Serialización de URIs `file://` y tramas JSON-RPC con cabecera `Content-Length`.

use std::io::{BufRead, Write};
use std::path::Path;
use std::process::ChildStdin;

use serde_json::Value;

/// Convierte una ruta local (Windows, Linux o macOS) en URI `file://` compatible con LSP.
pub(super) fn path_to_uri(path: &Path) -> String {
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut s = abs.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = s.strip_prefix("//?/") {
        s = stripped.to_string();
    }
    let prefix = if s.starts_with('/') {
        "file://"
    } else {
        "file:///"
    };
    let mut out = String::with_capacity(prefix.len() + s.len() + 8);
    out.push_str(prefix);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b':') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Limpia una URI `file://` para mostrarla como ruta legible en resultados de búsqueda.
pub(super) fn uri_to_display(uri: &str) -> String {
    let trimmed = uri
        .strip_prefix("file:///")
        .or_else(|| uri.strip_prefix("file://"))
        .unwrap_or(uri);
    trimmed.replace("%20", " ")
}

/// Escribe un mensaje JSON-RPC en `stdin` del servidor LSP usando el formato `Content-Length`.
pub(super) fn write_lsp_frame(stdin: &mut ChildStdin, payload: &Value) -> Result<(), String> {
    let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    stdin
        .write_all(header.as_bytes())
        .and_then(|_| stdin.write_all(body.as_bytes()))
        .and_then(|_| stdin.flush())
        .map_err(|e| format!("LSP write failed: {e}"))
}

/// Lee una trama completa `Content-Length` desde el `stdout` del servidor LSP.
pub(super) fn read_lsp_frame<R: BufRead>(reader: &mut R) -> Option<Value> {
    let mut content_len: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 {
            return None;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            content_len = rest.trim().parse::<usize>().ok();
        }
    }
    let len = content_len?;
    if len > 16 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}
