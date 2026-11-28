//! Cliente HTTP/HTTPS nativo en Rust (`ureq` + `rustls`), multiplataforma (Windows/Linux/macOS).
//!
//! Reemplaza las llamadas externas a `curl`/`curl.exe` con un pool keep-alive compartido,
//! sin procesos secundarios, sin depender de OpenSSL del sistema y con límite estricto de bytes.

use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

const DEFAULT_USER_AGENT: &str = "Cockpit-Runtime/1.0";

/// Respuesta HTTP cruda devolviendo siempre el código de estado y los bytes acotados.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub truncated: bool,
}

impl HttpResponse {
    pub fn text_lossy(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Opciones de una petición HTTP/HTTPS síncrona y acotada en memoria.
#[derive(Debug, Clone)]
pub struct HttpRequest<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub body: Option<&'a [u8]>,
    pub content_type: Option<&'a str>,
    pub timeout_secs: u64,
    pub connect_timeout_secs: u64,
    pub max_bytes: usize,
    pub allow_http: bool,
    pub proxy: Option<&'a str>,
}

impl<'a> HttpRequest<'a> {
    pub fn get(url: &'a str) -> Self {
        Self {
            method: "GET",
            url,
            headers: &[],
            body: None,
            content_type: None,
            timeout_secs: 15,
            connect_timeout_secs: 5,
            max_bytes: 2 * 1024 * 1024,
            allow_http: false,
            proxy: None,
        }
    }

    pub fn post(url: &'a str, body: &'a [u8], content_type: &'a str) -> Self {
        Self {
            method: "POST",
            url,
            headers: &[],
            body: Some(body),
            content_type: Some(content_type),
            timeout_secs: 15,
            connect_timeout_secs: 5,
            max_bytes: 2 * 1024 * 1024,
            allow_http: false,
            proxy: None,
        }
    }
}

fn shared_default_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout_read(Duration::from_secs(20))
            .timeout_write(Duration::from_secs(15))
            .user_agent(DEFAULT_USER_AGENT)
            .build()
    })
}

fn build_custom_agent(
    connect_timeout_secs: u64,
    timeout_secs: u64,
    proxy: Option<&str>,
) -> Result<ureq::Agent, String> {
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(connect_timeout_secs.max(1)))
        .timeout(Duration::from_secs(timeout_secs.max(1)))
        .user_agent(DEFAULT_USER_AGENT);
    if let Some(p) = proxy.map(str::trim).filter(|s| !s.is_empty()) {
        let parsed = ureq::Proxy::new(p).map_err(|e| format!("Proxy inválido `{p}`: {e}"))?;
        builder = builder.proxy(parsed);
    }
    Ok(builder.build())
}

pub fn validate_url_scheme(url: &str, allow_http: bool) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.starts_with("https://") {
        return Ok(());
    }
    if allow_http && trimmed.starts_with("http://") {
        return Ok(());
    }
    if allow_http {
        Err("URL inválida: debe empezar con http:// o https://".into())
    } else {
        Err("Solo se permiten URLs HTTPS en esta petición.".into())
    }
}

fn read_bounded(resp: ureq::Response, max_bytes: usize) -> Result<HttpResponse, String> {
    let status = resp.status();
    let cap = max_bytes.max(1);
    let mut reader = resp.into_reader().take((cap as u64).saturating_add(1));
    let mut buf = Vec::with_capacity(cap.min(64 * 1024));
    reader
        .read_to_end(&mut buf)
        .map_err(|e| format!("Error leyendo respuesta HTTP: {e}"))?;
    let truncated = buf.len() > cap;
    if truncated {
        buf.truncate(cap);
    }
    Ok(HttpResponse {
        status,
        body: buf,
        truncated,
    })
}

/// Ejecuta una petición HTTP/HTTPS con pool keep-alive (cuando no requiere proxy/timeout atípico).
pub fn send(req: &HttpRequest<'_>) -> Result<HttpResponse, String> {
    validate_url_scheme(req.url, req.allow_http)?;
    let use_shared = req.proxy.is_none()
        && req.connect_timeout_secs == 5
        && req.timeout_secs <= 20;

    let owned_agent;
    let agent = if use_shared {
        shared_default_agent()
    } else {
        owned_agent = build_custom_agent(req.connect_timeout_secs, req.timeout_secs, req.proxy)?;
        &owned_agent
    };

    let mut ureq_req = agent
        .request(req.method, req.url)
        .timeout(Duration::from_secs(req.timeout_secs.max(1)));
    let mut has_ua = false;
    for (k, v) in req.headers {
        if k.eq_ignore_ascii_case("user-agent") {
            has_ua = true;
        }
        ureq_req = ureq_req.set(k, v);
    }
    if !has_ua {
        ureq_req = ureq_req.set("User-Agent", DEFAULT_USER_AGENT);
    }
    if let Some(ct) = req.content_type {
        ureq_req = ureq_req.set("Content-Type", ct);
    }

    let result = match req.body {
        Some(bytes) => ureq_req.send_bytes(bytes),
        None => ureq_req.call(),
    };

    match result {
        Ok(resp) => read_bounded(resp, req.max_bytes),
        Err(ureq::Error::Status(_, resp)) => read_bounded(resp, req.max_bytes),
        Err(ureq::Error::Transport(t)) => Err(format!("Error HTTP: {t}")),
    }
}

/// Descarga texto plano/JSON por GET (solo 2xx se considera éxito).
pub fn get_text(
    url: &str,
    headers: &[(&str, &str)],
    timeout_secs: u64,
    max_bytes: usize,
    allow_http: bool,
    proxy: Option<&str>,
) -> Result<String, String> {
    let mut req = HttpRequest::get(url);
    req.headers = headers;
    req.timeout_secs = timeout_secs;
    req.max_bytes = max_bytes;
    req.allow_http = allow_http;
    req.proxy = proxy;
    let resp = send(&req)?;
    if (200..300).contains(&resp.status) {
        Ok(resp.text_lossy())
    } else {
        Err(format!(
            "HTTP {}: {}",
            resp.status,
            resp.text_lossy().chars().take(240).collect::<String>()
        ))
    }
}

/// Descarga bytes binarios por GET (solo 2xx se considera éxito).
pub fn get_bytes(
    url: &str,
    headers: &[(&str, &str)],
    timeout_secs: u64,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let mut req = HttpRequest::get(url);
    req.headers = headers;
    req.timeout_secs = timeout_secs;
    req.max_bytes = max_bytes;
    req.allow_http = false;
    let resp = send(&req)?;
    if (200..300).contains(&resp.status) {
        Ok(resp.body)
    } else {
        Err(format!("HTTP {} descargando {}", resp.status, url))
    }
}

/// Construye un cuerpo `multipart/form-data` RFC 7578 en Rust puro para subir archivos (p. ej. WAV a Whisper).
pub fn build_multipart_body(
    boundary: &str,
    fields: &[(&str, &str)],
    file_field: &str,
    file_name: &str,
    file_mime: &str,
    file_bytes: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(file_bytes.len() + 512);
    for (k, v) in fields {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes(),
        );
    }
    out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    out.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"{file_field}\"; filename=\"{file_name}\"\r\nContent-Type: {file_mime}\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(file_bytes);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

/// Envía un archivo por `multipart/form-data` sobre HTTPS sin procesos `curl`.
pub fn post_multipart_file(
    url: &str,
    headers: &[(&str, &str)],
    fields: &[(&str, &str)],
    file_field: &str,
    file_path: &Path,
    file_mime: &str,
    timeout_secs: u64,
    proxy: Option<&str>,
) -> Result<HttpResponse, String> {
    let file_bytes =
        std::fs::read(file_path).map_err(|e| format!("No se pudo leer `{}`: {e}", file_path.display()))?;
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload.bin");
    let boundary = format!("----CockpitBoundary{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1));
    let body = build_multipart_body(&boundary, fields, file_field, file_name, file_mime, &file_bytes);
    let ct = format!("multipart/form-data; boundary={boundary}");
    let mut req = HttpRequest::post(url, &body, &ct);
    req.headers = headers;
    req.timeout_secs = timeout_secs;
    req.max_bytes = 2 * 1024 * 1024;
    req.allow_http = false;
    req.proxy = proxy;
    send(&req)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_https_when_http_disallowed() {
        assert!(validate_url_scheme("https://example.com/a", false).is_ok());
        assert!(validate_url_scheme("http://127.0.0.1:47823/v1/hello", false).is_err());
        assert!(validate_url_scheme("http://127.0.0.1:47823/v1/hello", true).is_ok());
        assert!(validate_url_scheme("file:///etc/passwd", true).is_err());
    }

    #[test]
    fn multipart_payload_contains_fields_and_file() {
        let body = build_multipart_body(
            "B123",
            &[("model", "whisper-1"), ("response_format", "json")],
            "file",
            "voice.wav",
            "audio/wav",
            b"RIFFDATA",
        );
        let s = String::from_utf8_lossy(&body);
        assert!(s.contains("--B123\r\n"));
        assert!(s.contains("name=\"model\"\r\n\r\nwhisper-1\r\n"));
        assert!(s.contains("filename=\"voice.wav\""));
        assert!(s.contains("RIFFDATA\r\n--B123--\r\n"));
    }
}
