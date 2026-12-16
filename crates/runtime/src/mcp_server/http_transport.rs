//! Transporte HTTP JSON-RPC stateless para MCP sobre `hyper` (0 dependencias extra; sin SSE ni OAuth 2.1).
//!
//! Endpoints:
//! - `GET /.well-known/mcp.json`: documento de descubrimiento (`server/discover`).
//! - `POST /mcp`: JSON-RPC 2.0 síncrono (petición única o lote), soporta `Mcp-Session-Id`.
//! - `DELETE /mcp`: cierre limpio de sesión MCP.

use std::net::SocketAddr;
use std::sync::Arc;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::service::service_fn;
use hyper::{HeaderMap, Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::protocol::handle_request;

const MAX_BATCH_RPCS: usize = 24;

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    std::hint::black_box(diff) == 0
}

/// Carga el token Bearer desde `COCKPIT_MCP_HTTP_TOKEN` o genera 32 bytes aleatorios en hex.
fn load_or_generate_http_token() -> (String, bool) {
    if let Ok(raw) = std::env::var("COCKPIT_MCP_HTTP_TOKEN") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return (trimmed.to_string(), true);
        }
    }
    let rng = SystemRandom::new();
    let mut buf = [0u8; 32];
    let _ = rng.fill(&mut buf);
    let mut hex = String::with_capacity(64);
    for b in buf {
        hex.push_str(&format!("{b:02x}"));
    }
    (hex, false)
}

fn redacted_token_hint(token: &str) -> String {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() <= 8 {
        "***".to_string()
    } else {
        let head: String = chars[..4].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}...{tail}")
    }
}

fn is_loopback_host_port(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    if let Some(rest) = trimmed.strip_prefix("[::1]") {
        return rest.is_empty()
            || rest
                .strip_prefix(':')
                .is_some_and(|p| !p.is_empty() && p.parse::<u16>().is_ok());
    }
    let (host, port_opt) = match trimmed.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (trimmed, None),
    };
    if let Some(p) = port_opt
        && (p.is_empty() || p.parse::<u16>().is_err())
    {
        return false;
    }
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1"
}

fn is_loopback_origin(raw: &str) -> bool {
    let trimmed = raw.trim();
    let rest = if let Some(r) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("HTTP://"))
    {
        r
    } else if let Some(r) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
    {
        r
    } else {
        return false;
    };
    if rest.contains('/') || rest.contains('?') || rest.contains('#') || rest.contains('@') {
        return false;
    }
    is_loopback_host_port(rest)
}

/// Valida cabeceras anti-DNS-rebinding, anti-CSRF (`Origin`/`Sec-Fetch-Site`), `Content-Type`
/// y autenticación `Authorization: Bearer <token>` en tiempo constante.
pub(super) fn validate_loopback_http_request(
    method: &Method,
    headers: &HeaderMap,
    expected_token: &str,
) -> Result<(), (u16, &'static str)> {
    let host = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !is_loopback_host_port(host) {
        return Err((403, "Forbidden: non-loopback Host header"));
    }

    if let Some(origin_val) = headers.get("origin") {
        let Ok(origin_str) = origin_val.to_str() else {
            return Err((403, "Forbidden: invalid Origin header"));
        };
        if !is_loopback_origin(origin_str) {
            return Err((403, "Forbidden: non-loopback Origin header"));
        }
    }

    if let Some(sfs_val) = headers.get("sec-fetch-site") {
        let sfs = sfs_val
            .to_str()
            .unwrap_or("cross-site")
            .trim()
            .to_ascii_lowercase();
        if sfs == "cross-site" || sfs == "same-site" {
            return Err((403, "Forbidden: cross-site browser request rejected"));
        }
    }

    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let Some(provided) = auth
        .strip_prefix("Bearer ")
        .or_else(|| auth.strip_prefix("bearer "))
        .map(str::trim)
    else {
        return Err((401, "Unauthorized: missing Bearer token"));
    };
    if expected_token.is_empty()
        || !constant_time_eq(provided.as_bytes(), expected_token.as_bytes())
    {
        return Err((401, "Unauthorized: invalid Bearer token"));
    }

    if *method == Method::POST {
        let ct = headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let media_type = ct.split(';').next().unwrap_or("").trim();
        if !media_type.eq_ignore_ascii_case("application/json") {
            return Err((415, "Unsupported Media Type: expected Content-Type: application/json"));
        }
    }

    Ok(())
}

/// Resultado serializado de un despacho HTTP MCP para reutilizar tanto en el servidor
/// dedicado (`--mcp-http`) como en `remote_server`.
pub struct McpHttpReply {
    pub status: u16,
    pub session_id: Option<String>,
    pub body: Option<Value>,
}

/// Procesa una petición HTTP MCP (`GET /.well-known/mcp.json`, `POST /mcp`, `DELETE /mcp`).
pub fn dispatch_mcp_http(
    method: &str,
    path: &str,
    session_id_hdr: Option<&str>,
    body_bytes: &[u8],
    endpoint_url: &str,
    allow_pc_control: bool,
) -> McpHttpReply {
    if method.eq_ignore_ascii_case("GET") && path == "/.well-known/mcp.json" {
        let mut reply = http_discovery(Value::Null, &Value::Null, endpoint_url, allow_pc_control);
        return McpHttpReply {
            status: 200,
            session_id: None,
            body: Some(reply["result"].take()),
        };
    }
    if method.eq_ignore_ascii_case("DELETE") && path == "/mcp" {
        return McpHttpReply {
            status: 204,
            session_id: session_id_hdr.map(str::to_string),
            body: None,
        };
    }
    if !method.eq_ignore_ascii_case("POST") || path != "/mcp" {
        return McpHttpReply {
            status: 404,
            session_id: None,
            body: Some(json!({ "error": "Not found; use POST /mcp or GET /.well-known/mcp.json" })),
        };
    }
    let Ok(payload) = serde_json::from_slice::<Value>(body_bytes) else {
        return McpHttpReply {
            status: 400,
            session_id: None,
            body: Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "Invalid JSON payload" }
            })),
        };
    };
    if let Some(batch) = payload.as_array()
        && batch.len() > MAX_BATCH_RPCS
    {
        return McpHttpReply {
            status: 400,
            session_id: None,
            body: Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {
                    "code": -32600,
                    "message": format!("Batch exceeds the limit of {MAX_BATCH_RPCS} RPCs. No requests executed.")
                }
            })),
        };
    }
    let sid = session_id_hdr
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("cockpit-{}", orchestrator_core::AgentId::new().short()));

    if let Some(batch) = payload.as_array() {
        let mut responses = Vec::new();
        for item in batch {
            if let Some(resp) = dispatch_single_rpc(item, endpoint_url, allow_pc_control) {
                responses.push(resp);
            }
        }
        return if responses.is_empty() {
            McpHttpReply {
                status: 202,
                session_id: Some(sid),
                body: None,
            }
        } else {
            McpHttpReply {
                status: 200,
                session_id: Some(sid),
                body: Some(Value::Array(responses)),
            }
        };
    }

    match dispatch_single_rpc(&payload, endpoint_url, allow_pc_control) {
        Some(resp) => McpHttpReply {
            status: 200,
            session_id: Some(sid),
            body: Some(resp),
        },
        None => McpHttpReply {
            status: 202,
            session_id: Some(sid),
            body: None,
        },
    }
}

fn http_discovery(id: Value, params: &Value, endpoint_url: &str, allow_pc_control: bool) -> Value {
    // Conservar el filtrado de capacidades por sesión y cambiar solo el endpoint del transporte.
    let mut reply = handle_request(id, "server/discover", params, allow_pc_control);
    if let Some(endpoint) = reply.pointer_mut("/result/transports/httpJsonRpc/endpoint") {
        *endpoint = Value::from(endpoint_url);
    }
    reply
}

fn dispatch_single_rpc(req: &Value, endpoint_url: &str, allow_pc_control: bool) -> Option<Value> {
    let id = req.get("id").cloned()?;
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);
    Some(if method == "server/discover" {
        http_discovery(id, params, endpoint_url, allow_pc_control)
    } else {
        handle_request(id, method, params, allow_pc_control)
    })
}

/// Convierte un [`McpHttpReply`] a una respuesta `hyper::Response<Full<Bytes>>`.
pub fn into_hyper_response(reply: McpHttpReply) -> Response<Full<Bytes>> {
    let status = StatusCode::from_u16(reply.status).unwrap_or(StatusCode::OK);
    let mut builder = Response::builder()
        .status(status)
        .header("content-type", "application/json; charset=utf-8")
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .header("mcp-protocol-version", "2026-07-28");
    if let Some(sid) = reply.session_id {
        builder = builder.header("mcp-session-id", sid);
    }
    let bytes = match reply.body {
        Some(val) => serde_json::to_vec(&val).unwrap_or_else(|_| b"{}".to_vec()),
        None => Vec::new(),
    };
    builder
        .body(Full::new(Bytes::from(bytes)))
        .expect("static headers")
}

/// Wrapper síncrono conveniente para invocar `--mcp-http` desde `orchestrator-ui` sin depender de `tokio`.
pub fn run_streamable_http_blocking(port: u16, allow_pc_control: bool) -> Result<(), String> {
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(run_streamable_http(port, allow_pc_control))
}

/// Inicia el servidor MCP Streamable HTTP dedicado en `127.0.0.1:<port>` (solo loopback).
pub async fn run_streamable_http(port: u16, allow_pc_control: bool) -> Result<(), String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|e| format!("No se pudo abrir MCP Streamable HTTP en {addr}: {e}"))?;
    // El puerto solicitado puede ser 0, en cuyo caso lo asigna el sistema operativo.
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let endpoint = format!("{}/mcp", crate::http_client::loopback_origin(port));
    let (token, from_env) = load_or_generate_http_token();
    let token = Arc::new(token);
    let token_src = if from_env {
        "env:COCKPIT_MCP_HTTP_TOKEN"
    } else {
        "ephemeral-random (set COCKPIT_MCP_HTTP_TOKEN for deterministic clients)"
    };
    eprintln!(
        "Cockpit MCP 2.0 Streamable HTTP listening on {endpoint} (discover: http://127.0.0.1:{port}/.well-known/mcp.json, auth=Bearer {} [{token_src}])",
        redacted_token_hint(&token)
    );

    loop {
        let Ok((stream, _peer)) = listener.accept().await else {
            continue;
        };
        let ep = endpoint.clone();
        let expected_token = Arc::clone(&token);
        tokio::spawn(async move {
            let io = TokioIo::new(stream);
            let svc = service_fn(move |req: Request<Incoming>| {
                let ep_req = ep.clone();
                let tok_req = Arc::clone(&expected_token);
                async move {
                    if let Err((status, msg)) =
                        validate_loopback_http_request(req.method(), req.headers(), &tok_req)
                    {
                        return Ok::<_, hyper::Error>(into_hyper_response(McpHttpReply {
                            status,
                            session_id: None,
                            body: Some(json!({ "error": msg })),
                        }));
                    }
                    let method = req.method().as_str().to_string();
                    let path = req.uri().path().to_string();
                    let sid = req
                        .headers()
                        .get("mcp-session-id")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    let body = if req.method() == Method::POST {
                        match Limited::new(req.into_body(), 2 * 1024 * 1024).collect().await {
                            Ok(c) => c.to_bytes().to_vec(),
                            Err(_) => {
                                return Ok::<_, hyper::Error>(into_hyper_response(McpHttpReply {
                                    status: 413,
                                    session_id: None,
                                    body: Some(json!({ "error": "Payload too large" })),
                                }));
                            }
                        }
                    } else {
                        Vec::new()
                    };
                    let reply = tokio::task::spawn_blocking(move || {
                        dispatch_mcp_http(
                            &method,
                            &path,
                            sid.as_deref(),
                            &body,
                            &ep_req,
                            allow_pc_control,
                        )
                    })
                    .await
                    .unwrap_or(McpHttpReply {
                        status: 500,
                        session_id: None,
                        body: Some(json!({ "error": "MCP worker panicked" })),
                    });
                    Ok::<_, hyper::Error>(into_hyper_response(reply))
                }
            });
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(io, svc)
                .await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper::header::{AUTHORIZATION, CONTENT_TYPE, HOST, HeaderValue, ORIGIN};

    const CUSTOM_ENDPOINT: &str = "http://127.0.0.1:51999/mcp";

    fn post(payload: &Value) -> McpHttpReply {
        let body = serde_json::to_vec(payload).unwrap();
        dispatch_mcp_http("POST", "/mcp", Some("session"), &body, CUSTOM_ENDPOINT, false)
    }

    #[test]
    fn discovery_uses_default_or_bound_endpoint_and_preserves_permissions() {
        let default = handle_request(json!(1), "server/discover", &Value::Null, false);
        assert_eq!(
            default["result"]["transports"]["httpJsonRpc"]["endpoint"],
            "http://127.0.0.1:48622/mcp"
        );

        let discover = json!({"jsonrpc":"2.0","id":"discover","method":"server/discover"});
        let check = || {
            let get = dispatch_mcp_http("GET", "/.well-known/mcp.json", None, &[], CUSTOM_ENDPOINT, false);
            let doc = get.body.unwrap();
            assert_eq!(doc["transports"]["httpJsonRpc"]["endpoint"], CUSTOM_ENDPOINT);
            let single = post(&discover).body.unwrap();
            assert_eq!(single["id"], "discover");
            assert_eq!(single["result"], doc);
            let batch = post(&json!([{"method":"notifications/initialized"}, discover])).body.unwrap();
            assert_eq!(batch, json!([single]));
            doc
        };
        super::super::with_permission_profile_for_test(
            orchestrator_core::PermissionProfile::SafeReadOnly,
            || assert!(check()["capabilities"]["tasks"].get("cancel").is_none()),
        );
        super::super::with_remote_run_for_test(true, || {
            assert_eq!(check()["capabilities"], json!({"tools":{"listChanged":false}}));
        });
    }

    #[test]
    fn http_batch_accepts_twenty_four_and_rejects_twenty_five_before_dispatch() {
        let mut requests: Vec<_> = (1..=24)
            .map(|id| json!({"jsonrpc":"2.0","id":id,"method":"ping"}))
            .collect();
        let accepted = post(&json!(requests));
        assert_eq!(accepted.status, 200);
        assert_eq!(accepted.session_id.as_deref(), Some("session"));
        let replies = accepted.body.unwrap();
        assert_eq!(replies.as_array().unwrap().len(), 24);
        assert_eq!(replies[23]["id"], 24);

        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("unexpected.txt");
        requests.insert(0, json!({
            "jsonrpc": "2.0", "id": 0, "method": "tools/call",
            "params": {
                "name": "fs_patch",
                "arguments": { "path": marker, "target": "", "replacement": "unexpected" }
            }
        }));
        let rejected = post(&json!(requests));
        assert_eq!(rejected.status, 400);
        let error = rejected.body.unwrap();
        assert_eq!(error["id"], Value::Null);
        assert_eq!(error["error"]["code"], -32600);
        assert!(error["error"]["message"].as_str().unwrap().contains("24"));
        assert!(!marker.exists());
    }

    fn base_headers(host: &str, token: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(HOST, HeaderValue::from_str(host).unwrap());
        h.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
        );
        h.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        h
    }

    #[test]
    fn validates_bearer_host_origin_sec_fetch_site_and_content_type() {
        let tok = "0123456789abcdef0123456789abcdef";

        // Valid loopback hosts
        for host in ["127.0.0.1:48621", "127.0.0.1", "localhost:48621", "localhost", "[::1]:48621", "[::1]"] {
            let h = base_headers(host, tok);
            assert!(validate_loopback_http_request(&Method::POST, &h, tok).is_ok(), "host={host}");
        }

        // DNS rebinding Host rejected
        let bad_host = base_headers("evil.example:48621", tok);
        assert_eq!(validate_loopback_http_request(&Method::POST, &bad_host, tok).unwrap_err().0, 403);
        let spoof_host = base_headers("127.0.0.1.evil.com", tok);
        assert_eq!(validate_loopback_http_request(&Method::POST, &spoof_host, tok).unwrap_err().0, 403);

        // Non-loopback Origin rejected, loopback Origin allowed
        let mut bad_origin = base_headers("127.0.0.1:48621", tok);
        bad_origin.insert(ORIGIN, HeaderValue::from_static("https://attacker.test"));
        assert_eq!(validate_loopback_http_request(&Method::POST, &bad_origin, tok).unwrap_err().0, 403);

        let mut ok_origin = base_headers("127.0.0.1:48621", tok);
        ok_origin.insert(ORIGIN, HeaderValue::from_static("http://localhost:3000"));
        assert!(validate_loopback_http_request(&Method::POST, &ok_origin, tok).is_ok());

        // Cross-site / same-site Sec-Fetch-Site rejected
        for sfs in ["cross-site", "same-site"] {
            let mut h = base_headers("127.0.0.1:48621", tok);
            h.insert("sec-fetch-site", HeaderValue::from_static(sfs));
            assert_eq!(validate_loopback_http_request(&Method::POST, &h, tok).unwrap_err().0, 403);
        }

        // Wrong or missing Bearer rejected
        let bad_tok = base_headers("127.0.0.1:48621", "wrong");
        assert_eq!(validate_loopback_http_request(&Method::POST, &bad_tok, tok).unwrap_err().0, 401);
        let mut no_tok = base_headers("127.0.0.1:48621", tok);
        no_tok.remove(AUTHORIZATION);
        assert_eq!(validate_loopback_http_request(&Method::POST, &no_tok, tok).unwrap_err().0, 401);

        // POST requires application/json
        let mut bad_ct = base_headers("127.0.0.1:48621", tok);
        bad_ct.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain"));
        assert_eq!(validate_loopback_http_request(&Method::POST, &bad_ct, tok).unwrap_err().0, 415);

        // GET does not require Content-Type
        let mut get_h = base_headers("127.0.0.1:48621", tok);
        get_h.remove(CONTENT_TYPE);
        assert!(validate_loopback_http_request(&Method::GET, &get_h, tok).is_ok());
    }
}
