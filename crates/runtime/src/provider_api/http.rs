//! Cliente HTTPS nativo en Rust (`http_client`) con compatibilidad Windows/macOS/Linux
//! y lectura controlada de variables de entorno.

use serde_json::Value;

/// Lee y valida una variable secreta mediante `lookup`, rechazando valores vacíos o con caracteres de control.
pub(super) fn secret_from(
    name: &str,
    lookup: impl FnOnce(&str) -> Option<String>,
) -> Result<String, String> {
    lookup(name)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .ok_or_else(|| format!("Configura {name} en el equipo que ejecuta Cockpit."))
}

/// Lee un secreto desde `std::env::var`.
pub(super) fn secret(name: &str) -> Result<String, String> {
    secret_from(name, |key| std::env::var(key).ok())
}

/// Escapa un valor estilo `curl --config -` (conservado para tests de regresión).
#[cfg(test)]
pub(super) fn curl_quote(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    )
}

/// Separa el cuerpo HTTP y el código de estado final (conservado para tests de regresión).
#[cfg(test)]
pub(super) fn split_curl_status(stdout: &[u8]) -> Result<(u16, &[u8]), String> {
    let trimmed = stdout.strip_suffix(b"\r").unwrap_or(stdout);
    let (body, code_bytes) = match trimmed.iter().rposition(|&b| b == b'\n') {
        Some(pos) => (&trimmed[..pos], &trimmed[pos + 1..]),
        None => (&[][..], trimmed),
    };
    let code_str = std::str::from_utf8(code_bytes)
        .map_err(|_| "Respuesta HTTP no válida".to_string())?
        .trim();
    let status = code_str
        .parse::<u16>()
        .map_err(|_| "Código de estado HTTP no válido".to_string())?;
    Ok((status, body))
}

/// Ejecuta una petición HTTPS con cabeceras múltiples devolviendo `(status_code, body_bytes)`.
pub(super) fn https_with_headers_status(
    url: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
    timeout: u32,
) -> Result<(u16, Vec<u8>), String> {
    let proxy = if !crate::proton_vpn::vpn_routing_config().colab_and_apis
        || url.starts_with("https://generativelanguage.googleapis.com/")
        || url.starts_with("https://openrouter.ai/")
    {
        None
    } else {
        crate::router::detect_live_proxy_url()
    };
    let body_str = body.map(|b| b.to_string());
    let req = crate::http_client::HttpRequest {
        method: if body_str.is_some() { "POST" } else { "GET" },
        url,
        headers,
        body: body_str.as_deref().map(str::as_bytes),
        content_type: body_str.as_ref().map(|_| "application/json"),
        timeout_secs: u64::from(timeout.max(1)),
        connect_timeout_secs: 4,
        max_bytes: 524_288,
        allow_http: false,
        proxy: proxy.as_deref(),
    };
    let resp = crate::http_client::send(&req)?;
    Ok((resp.status, resp.body))
}

/// Ejecuta una petición HTTPS devolviendo `(status_code, body_bytes)`.
pub(super) fn https_with_status(
    url: &str,
    header: &str,
    body: Option<Value>,
    timeout: u32,
) -> Result<(u16, Vec<u8>), String> {
    let mut headers: Vec<(&str, &str)> = Vec::new();
    if let Some((k, v)) = header.split_once(':') {
        headers.push((k.trim(), v.trim()));
    }
    https_with_headers_status(url, &headers, body, timeout)
}

/// Ejecuta una petición HTTPS esperando JSON y error en códigos HTTP >= 400.
pub(super) fn https(
    url: &str,
    header: &str,
    body: Option<Value>,
    timeout: u32,
) -> Result<Value, String> {
    let (status, body_bytes) = https_with_status(url, header, body, timeout)?;
    if status >= 400 {
        return Err(format!("La API no respondió con éxito (HTTP {status})."));
    }
    serde_json::from_slice(&body_bytes).map_err(|_| "Respuesta de API no válida".into())
}

/// Codifica un fragmento para uso seguro en parámetros de consulta URL.
pub(super) fn url_component(value: &str) -> String {
    value
        .bytes()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'_' | b'.' | b'~') {
                char::from(ch).to_string()
            } else {
                format!("%{ch:02X}")
            }
        })
        .collect()
}
