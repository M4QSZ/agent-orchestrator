// cockpit-size: El orden de las rutas GET determina qué respuesta recibe cada URL y comparte el contexto de autenticación.
//! Enrutador HTTP principal, cliente Web PWA embebido (Android/iPhone/Desktop) y endpoints `GET /v1/*`.

use std::net::IpAddr;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{Value, json};

use crate::skills::app_data_dir;

use super::security::{
    accepts_gzip, ct_eq, device, etag_matches, is_allowed_browser_origin, is_allowed_local_host,
    local_mcp_token, maybe_gzip_response, percent_decode_simple, rate_limit_key, reply,
    sanitize_client_hash,
};
use super::types::{DESKTOP_CLIENT, DeviceRequest, DeviceResponse, PORT, Remote};

pub(super) const WEB_CLIENT_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/web_client.html"));

impl Remote {
    /// Punto de entrada HTTP: valida origen anti-CSRF, sirve la PWA web o despacha la API `/v1/*`.
    pub(super) async fn route(
        &self,
        request: Request<Incoming>,
        peer_ip: IpAddr,
    ) -> Response<Full<Bytes>> {
        let method = request.method().clone();
        let path = request.uri().path().to_string();
        let query = request.uri().query().unwrap_or("").to_string();
        let accept_gzip = accepts_gzip(request.headers());
        let host = request.headers().get(hyper::header::HOST).and_then(|h| h.to_str().ok());
        let origin = request.headers().get(hyper::header::ORIGIN).and_then(|h| h.to_str().ok());
        let sfs = request.headers().get("sec-fetch-site").and_then(|h| h.to_str().ok());
        let is_tunneled = request.headers().get("x-cockpit-tunneled").is_some();
        let client_hash = if is_tunneled {
            sanitize_client_hash(
                request
                    .headers()
                    .get("x-cockpit-client-hash")
                    .and_then(|h| h.to_str().ok()),
            )
        } else {
            None
        };
        let rate_key = rate_limit_key(peer_ip, is_tunneled, client_hash.as_deref());
        if !is_allowed_browser_origin(&method, &path, host, origin, sfs) {
            return reply(
                StatusCode::FORBIDDEN,
                json!({"error":"cross-origin request blocked"}),
            );
        }
        let token = request
            .headers()
            .get(hyper::header::AUTHORIZATION)
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "))
            .map(str::to_string);
        let safe_host = host
            .map(str::trim)
            .filter(|h| is_allowed_local_host(h))
            .map(str::to_string)
            .unwrap_or_else(|| format!("127.0.0.1:{PORT}"));
        if method == Method::GET && path == "/.well-known/mcp.json" {
            if is_tunneled {
                return reply(
                    StatusCode::FORBIDDEN,
                    json!({ "error": "MCP discovery is not accessible through relay tunnel" }),
                );
            }
            let trusted_device = device(&self.lock_state(), token.as_deref()).is_some_and(|d| d.trusted);
            let direct_loopback = peer_ip.is_loopback() && !is_tunneled;
            if !trusted_device && !direct_loopback {
                return reply(
                    StatusCode::UNAUTHORIZED,
                    json!({ "error": "MCP discovery requires non-tunneled loopback or trusted device" }),
                );
            }
            let ep = format!("http://{safe_host}/mcp");
            let rep = crate::mcp_server::dispatch_mcp_http("GET", &path, None, &[], &ep, false);
            return crate::mcp_server::into_hyper_response(rep);
        }
        if (method == Method::POST || method == Method::DELETE) && path == "/mcp" {
            if is_tunneled {
                return reply(
                    StatusCode::FORBIDDEN,
                    json!({ "error": "MCP HTTP is not accessible through relay tunnel" }),
                );
            }
            let ep = format!("http://{safe_host}/mcp");
            let sid = request
                .headers()
                .get("mcp-session-id")
                .and_then(|h| h.to_str().ok())
                .map(str::to_string);
            let local_secret_ok = peer_ip.is_loopback()
                && token
                    .as_deref()
                    .is_some_and(|t| ct_eq(t, local_mcp_token()));
            if !local_secret_ok {
                let caller = device(&self.lock_state(), token.as_deref()).cloned();
                match caller {
                    Some(d) if d.trusted => {}
                    Some(_) => {
                        return reply(
                            StatusCode::FORBIDDEN,
                            json!({ "error": "MCP HTTP requires a trusted paired device" }),
                        );
                    }
                    None => {
                        return reply(
                            StatusCode::UNAUTHORIZED,
                            json!({ "error": "MCP HTTP requires trusted Bearer token or local MCP secret" }),
                        );
                    }
                }
            }
            let body_bytes = if method == Method::POST {
                match Limited::new(request.into_body(), 2 * 1024 * 1024).collect().await {
                    Ok(c) => c.to_bytes().to_vec(),
                    Err(_) => return reply(StatusCode::PAYLOAD_TOO_LARGE, Value::Null),
                }
            } else {
                Vec::new()
            };
            let m_str = method.as_str().to_string();
            let rep = tokio::task::spawn_blocking(move || {
                crate::mcp_server::dispatch_mcp_http(
                    &m_str,
                    "/mcp",
                    sid.as_deref(),
                    &body_bytes,
                    &ep,
                    false,
                )
            })
            .await
            .unwrap_or(crate::mcp_server::McpHttpReply {
                status: 500,
                session_id: None,
                body: Some(json!({ "error": "MCP worker failed" })),
            });
            return crate::mcp_server::into_hyper_response(rep);
        }
        if method == Method::GET && path == "/" {
            let resp = Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "text/html; charset=utf-8")
                .header("cache-control", "no-store")
                .header("x-content-type-options", "nosniff")
                .header("x-frame-options", "DENY")
                .header("referrer-policy", "no-referrer")
                .header(
                    "content-security-policy",
                    "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' blob: data: https:; connect-src 'self'; frame-src https://docs.google.com https://drive.google.com https://www.figma.com https://view.officeapps.live.com https://onedrive.live.com; frame-ancestors 'none'; base-uri 'none'",
                )
                .body(Full::new(Bytes::from_static(WEB_CLIENT_HTML.as_bytes())))
                .expect("static headers");
            return maybe_gzip_response(resp, accept_gzip).await;
        }
        if method == Method::POST && path == "/v1/mesh" {
            let Ok(collected) = Limited::new(request.into_body(), 12_500_000).collect().await else {
                return reply(StatusCode::PAYLOAD_TOO_LARGE, Value::Null);
            };
            let resp = self.handle_mesh_envelope(&collected.to_bytes(), rate_key).await;
            return maybe_gzip_response(resp, accept_gzip).await;
        }
        let client_etag = request
            .headers()
            .get(hyper::header::IF_NONE_MATCH)
            .and_then(|h| h.to_str().ok())
            .map(|s| s.trim().to_string());
        let body_value = if method == Method::POST {
            let max_body = match path.as_str() {
                "/v1/upload" => 12_000_000,
                "/v1/sync/push" => 4_000_000,
                _ => 36_000,
            };
            let Ok(body) = Limited::new(request.into_body(), max_body).collect().await else {
                return reply(StatusCode::PAYLOAD_TOO_LARGE, Value::Null);
            };
            let Ok(value) = serde_json::from_slice::<Value>(&body.to_bytes()) else {
                return reply(StatusCode::BAD_REQUEST, Value::Null);
            };
            Some(value)
        } else {
            None
        };
        let resp = self
            .dispatch_api(
                method.clone(),
                &path,
                &query,
                token.as_deref(),
                body_value,
                client_etag.as_deref(),
                rate_key,
            )
            .await;
        if method == Method::GET
            && (path == "/v1/state"
                || path == "/v1/events"
                || (path.starts_with("/v1/threads/") && path.ends_with("/turns")))
        {
            maybe_gzip_response(resp, accept_gzip).await
        } else {
            resp
        }
    }

    /// Atiende las rutas `GET /v1/*` autenticadas por token Bearer.
    pub(super) async fn dispatch_get(
        &self,
        path: &str,
        query: &str,
        token: Option<&str>,
        client_etag: Option<&str>,
    ) -> Option<Response<Full<Bytes>>> {
        if path == "/v1/state" {
            let wait_secs = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("wait="))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
                .min(10);
            let build_state_reply = |snapshot: &Bytes, rev: u64, trusted: bool, pending_reqs: usize| {
                let etag = format!("\"rev-{rev}-t{}-p{pending_reqs}\"", u8::from(trusted));
                let raw = snapshot.as_ref();
                let trimmed = raw.strip_suffix(b"\n").unwrap_or(raw);
                let body_bytes = if trimmed == b"{}" {
                    Bytes::from(format!(
                        "{{\"trusted\":{trusted},\"pending_device_requests\":{pending_reqs}}}"
                    ))
                } else if trimmed.ends_with(b"}") && trimmed.len() >= 2 {
                    let mut out = Vec::with_capacity(trimmed.len() + 48);
                    out.extend_from_slice(&trimmed[..trimmed.len() - 1]);
                    out.extend_from_slice(
                        format!(",\"trusted\":{trusted},\"pending_device_requests\":{pending_reqs}}}")
                            .as_bytes(),
                    );
                    Bytes::from(out)
                } else {
                    snapshot.clone()
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json; charset=utf-8")
                    .header("etag", &etag)
                    .header("cache-control", "no-cache")
                    .header("x-content-type-options", "nosniff")
                    .body(Full::new(body_bytes))
                    .expect("static headers")
            };
            let notify = {
                let state = self.lock_state();
                let Some(dev) = device(&state, token) else {
                    return Some(reply(
                        StatusCode::UNAUTHORIZED,
                        json!({"error":"emparejamiento requerido"}),
                    ));
                };
                let trusted = dev.trusted;
                let pending_reqs = state.device_requests.len();
                let etag = format!(
                    "\"rev-{}-t{}-p{}\"",
                    state.rev,
                    u8::from(trusted),
                    pending_reqs
                );
                if !etag_matches(client_etag, &etag, state.rev) {
                    return Some(build_state_reply(
                        state.snapshot.as_ref(),
                        state.rev,
                        trusted,
                        pending_reqs,
                    ));
                }
                if wait_secs == 0 {
                    return Some(
                        Response::builder()
                            .status(StatusCode::NOT_MODIFIED)
                            .header("etag", &etag)
                            .header("cache-control", "no-cache")
                            .header("x-content-type-options", "nosniff")
                            .body(Full::new(Bytes::new()))
                            .expect("static headers"),
                    );
                }
                std::sync::Arc::clone(&state.event_notify)
            };
            // Long-poll race-free wakeup: arm waiter before re-checking ETag under lock.
            let notified = notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let state = self.lock_state();
                let Some(dev) = device(&state, token) else {
                    return Some(reply(
                        StatusCode::UNAUTHORIZED,
                        json!({"error":"emparejamiento requerido"}),
                    ));
                };
                let trusted = dev.trusted;
                let pending_reqs = state.device_requests.len();
                let current_etag = format!(
                    "\"rev-{}-t{}-p{}\"",
                    state.rev,
                    u8::from(trusted),
                    pending_reqs
                );
                if !etag_matches(client_etag, &current_etag, state.rev) {
                    return Some(build_state_reply(
                        state.snapshot.as_ref(),
                        state.rev,
                        trusted,
                        pending_reqs,
                    ));
                }
            }
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(wait_secs),
                notified,
            )
            .await;
            let state = self.lock_state();
            let Some(dev) = device(&state, token) else {
                return Some(reply(
                    StatusCode::UNAUTHORIZED,
                    json!({"error":"emparejamiento requerido"}),
                ));
            };
            let trusted = dev.trusted;
            let pending_reqs = state.device_requests.len();
            let final_etag = format!(
                "\"rev-{}-t{}-p{}\"",
                state.rev,
                u8::from(trusted),
                pending_reqs
            );
            if etag_matches(client_etag, &final_etag, state.rev) {
                return Some(
                    Response::builder()
                        .status(StatusCode::NOT_MODIFIED)
                        .header("etag", &final_etag)
                        .header("cache-control", "no-cache")
                        .header("x-content-type-options", "nosniff")
                        .body(Full::new(Bytes::new()))
                        .expect("static headers"),
                );
            }
            return Some(build_state_reply(
                state.snapshot.as_ref(),
                state.rev,
                trusted,
                pending_reqs,
            ));
        }
        if path == "/v1/events" {
            let notify = {
                let state = self.lock_state();
                if device(&state, token).is_none() {
                    return Some(reply(
                        StatusCode::UNAUTHORIZED,
                        json!({"error":"emparejamiento requerido"}),
                    ));
                }
                std::sync::Arc::clone(&state.event_notify)
            };
            let since_seq = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("since_seq="))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let limit = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("limit="))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(64);
            let wait_secs = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("wait="))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
                .min(25);
            // Register waiter before reading so events pushed concurrently never miss wakeup.
            let notified = notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let (mut latest_seq, mut rev, mut resync_required, mut events) =
                self.events_since(since_seq, limit);
            if wait_secs > 0 && events.is_empty() && !resync_required {
                let _ = tokio::time::timeout(
                    std::time::Duration::from_secs(wait_secs),
                    notified,
                )
                .await;
                let refreshed = self.events_since(since_seq, limit);
                latest_seq = refreshed.0;
                rev = refreshed.1;
                resync_required = refreshed.2;
                events = refreshed.3;
            }
            return Some(reply(
                StatusCode::OK,
                json!({
                    "latest_seq": latest_seq,
                    "rev": rev,
                    "resync_required": resync_required,
                    "events": events,
                }),
            ));
        }
        if let Some(rest) = path.strip_prefix("/v1/threads/")
            && let Some(thread_id) = rest.strip_suffix("/turns")
            && !thread_id.is_empty()
            && !thread_id.contains('/')
        {
            let (latest_seq, snapshot_bytes) = {
                let state = self.lock_state();
                if device(&state, token).is_none() {
                    return Some(reply(
                        StatusCode::UNAUTHORIZED,
                        json!({"error":"emparejamiento requerido"}),
                    ));
                }
                (state.event_seq, state.snapshot.clone())
            };
            let offset = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("offset="))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let limit = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("limit="))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(40)
                .clamp(1, 200);
            let thread_id_owned = thread_id.to_string();
            let data_dir = app_data_dir();
            let page_payload = tokio::task::spawn_blocking(move || {
                if let Ok((turns, total_turns)) =
                    crate::workspace_state::load_thread_turns_page_sqlite_in(
                        &data_dir,
                        &thread_id_owned,
                        offset,
                        limit,
                    )
                    && (total_turns > 0 || offset == 0)
                {
                    let has_more = offset.saturating_add(turns.len()) < total_turns;
                    return Some(json!({
                        "thread_id": thread_id_owned,
                        "offset": offset,
                        "limit": limit,
                        "total_turns": total_turns,
                        "has_more": has_more,
                        "latest_seq": latest_seq,
                        "turns": turns,
                    }));
                }
                if let Ok(snap_val) = serde_json::from_slice::<Value>(&snapshot_bytes)
                    && let Some(arr) = snap_val.get("threads").and_then(Value::as_array)
                    && let Some(thread) = arr
                        .iter()
                        .find(|t| t.get("id").and_then(Value::as_str) == Some(thread_id_owned.as_str()))
                {
                    let all_turns = thread
                        .get("turns")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let total_turns = all_turns.len();
                    let slice: Vec<Value> = all_turns.into_iter().skip(offset).take(limit).collect();
                    let has_more = offset.saturating_add(slice.len()) < total_turns;
                    return Some(json!({
                        "thread_id": thread_id_owned,
                        "offset": offset,
                        "limit": limit,
                        "total_turns": total_turns,
                        "has_more": has_more,
                        "latest_seq": latest_seq,
                        "turns": slice,
                    }));
                }
                None
            })
            .await
            .ok()
            .flatten();
            if let Some(payload) = page_payload {
                return Some(reply(StatusCode::OK, payload));
            }
            return Some(reply(
                StatusCode::NOT_FOUND,
                json!({"error":"hilo no encontrado"}),
            ));
        }
        if path == "/v1/performance" {
            if device(&self.lock_state(), token).is_none() {
                return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})));
            }
            return Some(reply(StatusCode::OK, json!(crate::resource_guard::performance_snapshot())));
        }
        if path == "/v1/hello" {
            let state = self.lock_state();
            return Some(match device(&state, token) {
                Some(d) => reply(
                    StatusCode::OK,
                    json!({"ok":true,"label":d.label,"desktop":d.client == DESKTOP_CLIENT,"trusted":d.trusted,"expires_at":d.expires_at,"mesh":!d.mesh_key_enc.is_empty()}),
                ),
                None => reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})),
            });
        }
        if path == "/v1/wallpaper" {
            let wp_path = {
                let state = self.lock_state();
                if device(&state, token).is_none() {
                    return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})));
                }
                state.wallpaper_path.clone()
            };
            let Some(pb) = wp_path.filter(|p| p.is_file()) else {
                return Some(reply(StatusCode::NOT_FOUND, json!({"error":"sin fondo de pantalla"})));
            };
            let Ok(meta) = std::fs::metadata(&pb) else {
                return Some(reply(StatusCode::NOT_FOUND, json!({"error":"sin fondo de pantalla"})));
            };
            if meta.len() == 0 || meta.len() > 48 * 1024 * 1024 {
                return Some(reply(StatusCode::PAYLOAD_TOO_LARGE, json!({"error":"fondo demasiado grande"})));
            }
            let Ok(bytes) = std::fs::read(&pb) else {
                return Some(reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":"no se pudo leer el fondo"})));
            };
            let ext = pb.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let mime = match ext.as_str() {
                "png" => "image/png",
                "webp" => "image/webp",
                "gif" => "image/gif",
                "bmp" => "image/bmp",
                "mp4" | "m4v" => "video/mp4",
                "webm" => "video/webm",
                "mov" => "video/quicktime",
                "mkv" => "video/x-matroska",
                _ => "image/jpeg",
            };
            return Some(
                Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", mime)
                    .header("Cache-Control", "private, max-age=300")
                    .header("X-Content-Type-Options", "nosniff")
                    .body(Full::new(Bytes::from(bytes)))
                    .unwrap_or_else(|_| reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":"response error"}))),
            );
        }
        if path == "/v1/attachment" || path == "/v1/file" {
            let images_only = path == "/v1/attachment";
            let (snapshot_bytes, rev, snapshot_hash) = {
                let state = self.lock_state();
                if device(&state, token).is_none() {
                    return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})));
                }
                (state.snapshot.clone(), state.rev, state.snapshot_hash)
            };
            let raw_path = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("path="))
                .map(percent_decode_simple)
                .unwrap_or_default();
            let clean_path = crate::attachments::strip_file_uri(&raw_path);
            let pb = std::path::PathBuf::from(&clean_path);
            if pb.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                return Some(reply(StatusCode::FORBIDDEN, json!({"error":"ruta no permitida"})));
            }
            let file_name_lower = pb
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if file_name_lower.starts_with(".env")
                || matches!(
                    file_name_lower.as_str(),
                    "id_rsa"
                        | "id_ed25519"
                        | "remote_key.json"
                        | "remote_devices.json"
                        | "credentials.json"
                        | "secrets.json"
                )
            {
                return Some(reply(StatusCode::FORBIDDEN, json!({"error":"archivo sensible bloqueado"})));
            }
            let ext = pb
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            let mime = match ext.as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "gif" => "image/gif",
                "bmp" => "image/bmp",
                "avif" => "image/avif",
                "heic" => "image/heic",
                "svg" => "image/svg+xml",
                _ if images_only => {
                    return Some(reply(
                        StatusCode::FORBIDDEN,
                        json!({"error":"solo imágenes permitidas"}),
                    ));
                }
                "pdf" => "application/pdf",
                "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                "odt" => "application/vnd.oasis.opendocument.text",
                "ods" => "application/vnd.oasis.opendocument.spreadsheet",
                "odp" => "application/vnd.oasis.opendocument.presentation",
                "rtf" => "application/rtf",
                "md" | "markdown" => "text/markdown; charset=utf-8",
                "txt" | "log" | "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "py" | "kt"
                | "kts" | "swift" | "go" | "java" | "c" | "cc" | "cpp" | "h" | "hpp" | "cs"
                | "css" | "scss" | "sql" | "sh" | "bash" | "ps1" | "rb" | "php" | "lua"
                | "luau" | "toml" | "yaml" | "yml" => "text/plain; charset=utf-8",
                "json" | "jsonl" => "application/json; charset=utf-8",
                "csv" => "text/csv; charset=utf-8",
                "tsv" => "text/tab-separated-values; charset=utf-8",
                "xml" => "application/xml; charset=utf-8",
                "html" | "htm" => "text/html; charset=utf-8",
                _ => {
                    return Some(reply(
                        StatusCode::FORBIDDEN,
                        json!({"error":"tipo de archivo no permitido"}),
                    ));
                }
            };
            let needs_sandbox = matches!(ext.as_str(), "svg" | "html" | "htm" | "xml");
            let download_mode = query
                .split('&')
                .any(|kv| kv == "download=1" || kv == "download=true");
            let cached_allowlist =
                super::lifecycle::lookup_cached_attachment_allowlist(&snapshot_bytes, rev, snapshot_hash);
            let data_dir = app_data_dir();
            let read_result = tokio::task::spawn_blocking(move || {
                let Ok(canon) = std::fs::canonicalize(&pb) else {
                    return Err((StatusCode::NOT_FOUND, "archivo no encontrado"));
                };
                let (dynamic_roots, dynamic_files) = cached_allowlist.unwrap_or_else(|| {
                    let (roots, files) = serde_json::from_slice::<Value>(&snapshot_bytes)
                        .ok()
                        .map(|v| super::lifecycle::extract_attachment_allowlist_from_value(&v))
                        .unwrap_or_default();
                    super::lifecycle::cache_attachment_allowlist(
                        &snapshot_bytes,
                        rev,
                        snapshot_hash,
                        roots,
                        files,
                    )
                });
                let in_allowed_root = [data_dir.join("attachments"), data_dir.join("previews")]
                    .into_iter()
                    .chain(dynamic_roots.iter().cloned())
                    .filter_map(|root| std::fs::canonicalize(root).ok())
                    .any(|root| canon.starts_with(&root))
                    || dynamic_files
                        .iter()
                        .filter_map(|f| std::fs::canonicalize(f).ok())
                        .any(|f| f == canon);
                if !in_allowed_root {
                    return Err((
                        StatusCode::FORBIDDEN,
                        "adjunto fuera de los directorios autorizados",
                    ));
                }
                let Ok(meta) = std::fs::metadata(&canon) else {
                    return Err((StatusCode::NOT_FOUND, "archivo no encontrado"));
                };
                if !meta.is_file() || meta.len() > 25 * 1024 * 1024 {
                    return Err((
                        StatusCode::PAYLOAD_TOO_LARGE,
                        "archivo demasiado grande (máx 25 MB)",
                    ));
                }
                let Ok(bytes) = std::fs::read(&canon) else {
                    return Err((StatusCode::NOT_FOUND, "no se pudo leer"));
                };
                let file_name = canon
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string);
                Ok((bytes, file_name))
            })
            .await;

            let (bytes, file_name) = match read_result {
                Ok(Ok(pair)) => pair,
                Ok(Err((status, msg))) => return Some(reply(status, json!({"error": msg}))),
                Err(_) => {
                    return Some(reply(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        json!({"error":"worker de adjuntos falló"}),
                    ));
                }
            };
            let mut builder = Response::builder()
                .status(StatusCode::OK)
                .header("content-type", mime)
                .header("cache-control", "private, max-age=300")
                .header("x-content-type-options", "nosniff");
            if needs_sandbox {
                builder = builder.header("content-security-policy", "sandbox");
            }
            if download_mode {
                let fallback_name = if images_only { "imagen.png" } else { "archivo" };
                let raw_fname = file_name.as_deref().unwrap_or(fallback_name);
                let cleaned: String = raw_fname
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
                    .take(128)
                    .collect();
                let trimmed = cleaned.trim();
                let fname = if trimmed.is_empty() || trimmed.starts_with('.') {
                    fallback_name
                } else {
                    trimmed
                };
                builder = builder.header(
                    "content-disposition",
                    format!("attachment; filename=\"{fname}\""),
                );
            }
            return Some(match builder.body(Full::new(Bytes::from(bytes))) {
                Ok(resp) => resp,
                Err(_) => reply(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({"error":"error construyendo respuesta de adjunto"}),
                ),
            });
        }
        if path == "/v1/diff" {
            let snapshot_bytes = {
                let state = self.lock_state();
                if device(&state, token).is_none() {
                    return Some(reply(
                        StatusCode::UNAUTHORIZED,
                        json!({"error":"emparejamiento requerido"}),
                    ));
                }
                state.snapshot.clone()
            };
            let requested_proj = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("project="))
                .map(percent_decode_simple)
                .unwrap_or_default();
            let snap_val: Value =
                serde_json::from_slice(&snapshot_bytes).unwrap_or_else(|_| json!({}));
            // Solo permite repositorios ya abiertos en el snapshot actual de Cockpit (sin path traversal).
            let mut allowed_projects: Vec<String> = Vec::new();
            if let Some(arr) = snap_val.get("projects").and_then(Value::as_array) {
                for p in arr {
                    if let Some(pp) = p.get("path").and_then(Value::as_str) {
                        allowed_projects.push(pp.to_string());
                    }
                }
            }
            if let Some(arr) = snap_val.get("threads").and_then(Value::as_array) {
                for t in arr {
                    if let Some(pp) = t.get("project_path").and_then(Value::as_str)
                        && !allowed_projects.iter().any(|x| x == pp)
                    {
                        allowed_projects.push(pp.to_string());
                    }
                }
            }
            let target_dir = if !requested_proj.trim().is_empty() {
                allowed_projects
                    .iter()
                    .find(|p| p.eq_ignore_ascii_case(requested_proj.trim()))
                    .cloned()
            } else {
                let active_id = snap_val
                    .get("active")
                    .or_else(|| snap_val.get("active_thread"))
                    .and_then(Value::as_str);
                snap_val
                    .get("threads")
                    .and_then(Value::as_array)
                    .and_then(|arr| {
                        arr.iter()
                            .find(|t| active_id.is_some() && t.get("id").and_then(Value::as_str) == active_id)
                            .or_else(|| arr.first())
                    })
                    .and_then(|t| t.get("project_path").and_then(Value::as_str))
                    .map(str::to_string)
                    .or_else(|| allowed_projects.first().cloned())
            };
            let Some(dir_str) = target_dir else {
                return Some(reply(
                    StatusCode::OK,
                    json!({"ok":true,"files":[],"hunks":[],"total_additions":0,"total_deletions":0}),
                ));
            };
            let payload = tokio::task::spawn_blocking(move || {
                let dir = std::path::PathBuf::from(&dir_str);
                let branch = crate::worktree::current_branch(&dir).unwrap_or_else(|| "HEAD".into());
                let base_branch = crate::worktree::detect_default_base_branch(&dir);
                let files = crate::worktree::list_partitioned_status(&dir).unwrap_or_default();
                let hunks = crate::worktree::load_multibuffer_hunks(&dir, 32).unwrap_or_default();
                let total_additions: usize = files.iter().map(|f| f.additions).sum();
                let total_deletions: usize = files.iter().map(|f| f.deletions).sum();
                json!({
                    "ok": true,
                    "project": dir_str,
                    "branch": branch,
                    "base_branch": base_branch,
                    "total_additions": total_additions,
                    "total_deletions": total_deletions,
                    "files": files,
                    "hunks": hunks,
                })
            })
            .await
            .unwrap_or_else(|_| json!({"ok":false,"error":"diff worker error"}));
            return Some(reply(StatusCode::OK, payload));
        }
        if path == "/v1/peers" {
            let state = self.lock_state();
            if device(&state, token).is_none() {
                return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})));
            }
            let peers: Vec<Value> = crate::remote_client::load_peers()
                .into_iter()
                .map(|p| json!({"id": p.id, "label": p.label, "origin": p.origin, "trusted": p.trusted}))
                .collect();
            return Some(reply(StatusCode::OK, json!({"peers": peers})));
        }
        if path == "/v1/stats" {
            let authed = {
                let state = self.lock_state();
                device(&state, token).is_some()
            };
            if !authed {
                return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})));
            }
            let snap = tokio::task::spawn_blocking(|| {
                let events = crate::accounts::load_usage_events();
                let persisted = crate::accounts::load_usage_stats();
                let all = crate::accounts::summarize_usage_period(
                    &events,
                    &persisted,
                    crate::accounts::UsagePeriod::All,
                    chrono::Utc::now().timestamp(),
                    40.0,
                );
                crate::accounts::PeerStatsSnapshot {
                    host: crate::remote_client::this_device_label(),
                    total_tokens: all.total_tokens,
                    turns: all.turns,
                    api_equivalent_usd: all.api_equivalent_usd,
                    cache_saved_usd: all.cache_saved_usd,
                    free_turns: all.free_turns,
                }
            })
            .await
            .unwrap_or_default();
            return Some(reply(StatusCode::OK, serde_json::to_value(snap).unwrap_or(Value::Null)));
        }
        if path == "/v1/sync/pull" {
            let caller_id = {
                let state = self.lock_state();
                match device(&state, token) {
                    Some(d) => d.id.to_string(),
                    None => return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"}))),
                }
            };
            let threads = tokio::task::spawn_blocking(move || {
                let mut merged = crate::workspace_state::load_workspace_state()
                    .map(|ws| ws.threads)
                    .unwrap_or_default();
                let mirror = crate::workspace_state::load_peer_mirror_in(&app_data_dir(), &caller_id);
                let _ = crate::workspace_state::merge_workspace_threads(&mut merged, mirror);
                let mut ws = crate::workspace_state::SavedWorkspaceState {
                    threads: merged,
                    ..Default::default()
                };
                crate::workspace_state::compact_state_for_disk(&mut ws);
                ws.threads
            })
            .await
            .unwrap_or_default();
            return Some(reply(
                StatusCode::OK,
                json!({"ok": true, "host": crate::remote_client::this_device_label(), "threads": threads}),
            ));
        }
        if path == "/v1/approvals" {
            let state = self.lock_state();
            if device(&state, token).is_none() {
                return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})));
            }
            drop(state);
            let list = crate::approvals::list_pending_approvals();
            return Some(reply(StatusCode::OK, json!({"approvals": list})));
        }
        if path == "/v1/device/pending" {
            let state = self.lock_state();
            if device(&state, token).is_none() {
                return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})));
            }
            let list: Vec<&DeviceRequest> = state.device_requests.iter().collect();
            return Some(reply(StatusCode::OK, json!({"requests": list})));
        }
        if path == "/v1/device/responses" {
            let state = self.lock_state();
            if device(&state, token).is_none() {
                return Some(reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})));
            }
            let list: Vec<&DeviceResponse> = state.device_responses.iter().collect();
            return Some(reply(StatusCode::OK, json!({"responses": list})));
        }
        None
    }
}
