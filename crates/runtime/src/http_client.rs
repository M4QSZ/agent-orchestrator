//! Cliente HTTP/HTTPS nativo en Rust (`ureq` + `rustls`), multiplataforma (Windows/Linux/macOS).
//!
//! Reemplaza las llamadas externas a `curl`/`curl.exe` con un pool keep-alive compartido,
//! sin procesos secundarios, sin depender de OpenSSL del sistema y con límite estricto de bytes.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use ring::rand::{SecureRandom, SystemRandom};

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

pub(crate) fn shared_default_agent() -> &'static ureq::Agent {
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

/// Cliente HTTP loopback compartido (sin redirecciones, timeouts sub-segundo) para sondeos CDP locales.
pub(crate) fn shared_loopback_fast_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .redirects(0)
            .timeout_connect(Duration::from_millis(450))
            .timeout_read(Duration::from_millis(900))
            .build()
    })
}

fn build_custom_agent(
    connect_timeout_secs: u64,
    timeout_secs: u64,
    proxy: Option<&str>,
) -> Result<ureq::Agent, String> {
    use std::collections::HashMap;
    use std::sync::Mutex;

    let norm_proxy = proxy
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let ct = connect_timeout_secs.max(1);
    let rt = timeout_secs.max(1);
    let key = (norm_proxy.clone(), ct, rt);

    static CUSTOM_AGENTS: OnceLock<Mutex<HashMap<(Option<String>, u64, u64), ureq::Agent>>> =
        OnceLock::new();
    let cache = CUSTOM_AGENTS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(agent) = guard.get(&key)
    {
        return Ok(agent.clone());
    }

    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(ct))
        .timeout(Duration::from_secs(rt))
        .user_agent(DEFAULT_USER_AGENT);
    if let Some(ref p) = norm_proxy {
        let parsed = ureq::Proxy::new(p).map_err(|e| format!("Proxy inválido `{p}`: {e}"))?;
        builder = builder.proxy(parsed);
    }
    let agent = builder.build();
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 8 {
            guard.clear();
        }
        guard.insert(key, agent.clone());
    }
    Ok(agent)
}

/// Construct the origin from the actual local service port.
pub(crate) fn loopback_origin(port: u16) -> String {
    format!("http://{}", std::net::SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
}

/// Only accept an explicit local TCP port, without userinfo or extra host text.
pub(crate) fn local_http_host(url: &str) -> Option<&str> {
    let authority = url.strip_prefix("http://")?.split(['/', '?', '#']).next()?;
    let (host, port) = authority.split_once(':')?;
    (matches!(host, "localhost" | "127.0.0.1")
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|p| p > 0))
        .then_some(host)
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

fn is_non_public_v4(ip: Ipv4Addr) -> bool {
    let oct = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        // 0.0.0.0/8 ("this network")
        || oct[0] == 0
        // CGNAT 100.64.0.0/10
        || (oct[0] == 100 && (oct[1] & 0xC0) == 64)
        // IETF protocol assignments 192.0.0.0/24 & TEST-NET/benchmark/reserved
        || (oct[0] == 192 && oct[1] == 0 && oct[2] == 0)
        || (oct[0] == 198 && (oct[1] == 18 || oct[1] == 19))
        || oct[0] >= 240
}

fn is_non_public_v6(ip: Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return true;
    }
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_non_public_v4(v4);
    }
    let seg0 = ip.segments()[0];
    // Link-local fe80::/10
    if (seg0 & 0xffc0) == 0xfe80 {
        return true;
    }
    // Unique local (ULA) fc00::/7
    if (seg0 & 0xfe00) == 0xfc00 {
        return true;
    }
    // Site-local deprecated fec0::/10
    if (seg0 & 0xffc0) == 0xfec0 {
        return true;
    }
    false
}

fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_non_public_v4(v4),
        IpAddr::V6(v6) => is_non_public_v6(v6),
    }
}

/// Valida que una URL apunte exclusivamente a un destino HTTP(S) público (protección SSRF).
///
/// Bloquea esquemas no HTTP(S), userinfo (`user:pass@`), nombres internos (`.local`,
/// `.internal`, `localhost`) y cualquier IP loopback, RFC1918, link-local, CGNAT,
/// unspecified o IPv6 ULA/link-local tras resolución DNS.
pub fn is_safe_public_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err("URL inválida o con caracteres de control/espacios.".into());
    }
    let (default_port, rest) = if let Some(r) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
    {
        (443u16, r)
    } else if let Some(r) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("HTTP://"))
    {
        (80u16, r)
    } else {
        return Err("URL inválida: solo se permiten esquemas http:// o https://.".into());
    };

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err("URL inválida: falta el host.".into());
    }
    if authority.contains('@') {
        return Err("URL bloqueada por seguridad: no se permite userinfo (`@`) en la URL.".into());
    }

    let (host_raw, port) = if let Some(after_open) = authority.strip_prefix('[') {
        let Some(close_idx) = after_open.find(']') else {
            return Err("URL inválida: dirección IPv6 mal formada.".into());
        };
        let host = &after_open[..close_idx];
        let rem = &after_open[close_idx + 1..];
        let port = if rem.is_empty() {
            default_port
        } else if let Some(p_str) = rem.strip_prefix(':') {
            p_str
                .parse::<u16>()
                .map_err(|_| format!("Puerto inválido `{p_str}` en URL."))?
        } else {
            return Err("URL inválida: sufijo inesperado tras literal IPv6.".into());
        };
        (host, port)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        let port = p_str
            .parse::<u16>()
            .map_err(|_| format!("Puerto inválido `{p_str}` en URL."))?;
        (h, port)
    } else {
        (authority, default_port)
    };

    let host = host_raw.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err("URL inválida: host vacío.".into());
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".home.arpa")
        || host == "metadata"
        || host == "metadata.google.internal"
    {
        return Err(format!("SSRF bloqueado: host interno/local `{host}` no permitido."));
    }

    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_non_public_ip(ip) {
            return Err(format!("SSRF bloqueado: dirección IP no pública `{ip}`."));
        }
        return Ok(());
    }

    let addrs = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("No se pudo resolver el host `{host}`: {e}"))?;
    let mut resolved_any = false;
    for sa in addrs {
        resolved_any = true;
        if is_non_public_ip(sa.ip()) {
            return Err(format!(
                "SSRF bloqueado: `{host}` resuelve a dirección no pública `{}`.",
                sa.ip()
            ));
        }
    }
    if !resolved_any {
        return Err(format!("SSRF bloqueado: `{host}` no resolvió a ninguna dirección."));
    }
    Ok(())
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

fn sanitize_multipart_header_value(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '"' | '\0'))
        .collect()
}

fn generate_non_colliding_boundary(fields: &[(&str, &str)], file_bytes: &[u8]) -> String {
    let rng = SystemRandom::new();
    for attempt in 0..16u8 {
        let mut bytes = [0u8; 16];
        let _ = rng.fill(&mut bytes);
        let mut hex = String::with_capacity(32);
        for b in bytes {
            hex.push_str(&format!("{b:02x}"));
        }
        let candidate = format!("----CockpitBoundary{hex}{attempt:x}");
        let needle = candidate.as_bytes();
        let in_file = file_bytes.windows(needle.len()).any(|w| w == needle);
        let in_fields = fields
            .iter()
            .any(|(k, v)| k.contains(&candidate) || v.contains(&candidate));
        if !in_file && !in_fields {
            return candidate;
        }
    }
    format!(
        "----CockpitBoundaryFallback{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1)
    )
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
    let safe_boundary = sanitize_multipart_header_value(boundary);
    let safe_file_field = sanitize_multipart_header_value(file_field);
    let safe_file_name = sanitize_multipart_header_value(file_name);
    let safe_file_mime = sanitize_multipart_header_value(file_mime);
    let mut out = Vec::with_capacity(file_bytes.len() + 512);
    for (k, v) in fields {
        let safe_k = sanitize_multipart_header_value(k);
        out.extend_from_slice(format!("--{safe_boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{safe_k}\"\r\n\r\n{v}\r\n").as_bytes(),
        );
    }
    out.extend_from_slice(format!("--{safe_boundary}\r\n").as_bytes());
    out.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"{safe_file_field}\"; filename=\"{safe_file_name}\"\r\nContent-Type: {safe_file_mime}\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(file_bytes);
    out.extend_from_slice(format!("\r\n--{safe_boundary}--\r\n").as_bytes());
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
    let boundary = generate_non_colliding_boundary(fields, &file_bytes);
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

    #[test]
    fn multipart_sanitizes_header_injection_and_generates_random_boundary() {
        let body = build_multipart_body(
            "B123",
            &[("evil\"\r\nX-Injected: 1", "val")],
            "file\r\n",
            "bad\"name\n.txt",
            "text/plain\r\nX-Bad: 1",
            b"DATA",
        );
        let s = String::from_utf8_lossy(&body);
        assert!(!s.contains("X-Injected:\r\n"));
        assert!(!s.contains("name=\"evil\"\r\n"));
        assert!(s.contains("filename=\"badname.txt\""));
        assert!(s.contains("Content-Type: text/plainX-Bad: 1\r\n\r\n"));

        let b1 = generate_non_colliding_boundary(&[], b"hello");
        let b2 = generate_non_colliding_boundary(&[], b"hello");
        assert_ne!(b1, b2);
        assert!(b1.starts_with("----CockpitBoundary"));
    }

    #[test]
    fn ssrf_guard_blocks_private_loopback_link_local_cgnat_ula_and_userinfo() {
        for bad in [
            "http://127.0.0.1/admin",
            "https://localhost/secret",
            "http://sub.localhost:8080/",
            "http://printer.local/",
            "http://metadata.google.internal/computeMetadata/v1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/",
            "http://172.16.0.1/",
            "http://192.168.1.1/",
            "http://100.64.0.1/",
            "http://0.0.0.0/",
            "http://[::1]/",
            "http://[::]/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://[fd12:3456::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:169.254.169.254]/",
            "https://user:pass@93.184.216.34/",
            "file:///etc/passwd",
        ] {
            assert!(
                is_safe_public_url(bad).is_err(),
                "expected SSRF guard to block `{bad}`"
            );
        }
        assert!(is_safe_public_url("https://93.184.216.34/docs").is_ok());
        assert!(is_safe_public_url("http://1.1.1.1/").is_ok());
    }
}
