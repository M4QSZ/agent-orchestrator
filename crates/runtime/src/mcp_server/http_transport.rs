//! Transporte HTTP JSON-RPC stateless para MCP sobre `hyper` (0 dependencias extra; sin SSE ni OAuth 2.1).
//!
//! Endpoints:
//! - `GET /.well-known/mcp.json`: documento de descubrimiento (`server/discover`).
//! - `POST /mcp`: JSON-RPC 2.0 síncrono (petición única o lote), soporta `Mcp-Session-Id`.
//! - `DELETE /mcp`: cierre limpio de sesión MCP.

use std::net::SocketAddr;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::protocol::handle_request;
use super::protocol_modern::discovery_document;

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
        return McpHttpReply {
            status: 200,
            session_id: None,
            body: Some(discovery_document(endpoint_url)),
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
    let sid = session_id_hdr
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("cockpit-{}", orchestrator_core::AgentId::new().short()));

    if let Some(batch) = payload.as_array() {
        let mut responses = Vec::new();
        for item in batch.iter().take(24) {
            if let Some(resp) = dispatch_single_rpc(item, allow_pc_control) {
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

    match dispatch_single_rpc(&payload, allow_pc_control) {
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

fn dispatch_single_rpc(req: &Value, allow_pc_control: bool) -> Option<Value> {
    let id = req.get("id").cloned()?;
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);
    Some(handle_request(id, method, &params, allow_pc_control))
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
    let endpoint = format!("http://127.0.0.1:{port}/mcp");
    eprintln!("Cockpit MCP 2.0 Streamable HTTP listening on {endpoint} (discover: http://127.0.0.1:{port}/.well-known/mcp.json)");

    loop {
        let Ok((stream, _peer)) = listener.accept().await else {
            continue;
        };
        let ep = endpoint.clone();
        tokio::spawn(async move {
            let io = TokioIo::new(stream);
            let svc = service_fn(move |req: Request<Incoming>| {
                let ep_req = ep.clone();
                async move {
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
