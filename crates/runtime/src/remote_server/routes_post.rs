//! Despachador de rutas `POST /v1/*` para prompts, sincronización, enlaces PC-a-PC y control remoto.

use std::net::{IpAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

use http_body_util::Full;
use hyper::body::Bytes;
use hyper::{Method, Response, StatusCode};
use orchestrator_core::AgentId;
use serde_json::{Value, json};

use crate::skills::app_data_dir;

use super::pairing::{exchange_peer_link_inbound, pair, sanitize_prompt};
use super::security::{audit, ct_eq, device, is_non_public_ip, reply};
use super::types::{
    Action, DeviceRequest, DeviceResponse, PendingPeerLink, Prompt, Remote, store,
};

/// Valida sintácticamente una URL de webhook HTTPS pública (sin userinfo, sin IP literal, sin dominios locales).
/// Devuelve `Some((host, port))` para posterior verificación DNS contra IPs privadas/metadata.
pub(super) fn parse_public_https_webhook(raw: &str) -> Option<(String, u16)> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f)
        || trimmed.contains('@')
        || trimmed.contains('\\')
    {
        return None;
    }
    let uri = trimmed.parse::<hyper::Uri>().ok()?;
    if uri.scheme_str() != Some("https") {
        return None;
    }
    let auth = uri.authority()?;
    if auth.as_str().contains('@') {
        return None;
    }
    let port = auth.port_u16().unwrap_or(443);
    if port == 0 {
        return None;
    }
    let host = auth.host().to_ascii_lowercase();
    if host.is_empty()
        || host.len() > 253
        || !host.contains('.')
        || host == "localhost"
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".localhost")
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
        || host.starts_with('[')
        || host.contains(':')
        || host.parse::<IpAddr>().is_ok()
    {
        return None;
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return None;
    }
    Some((host, port))
}

/// Valida que una URL de webhook sea HTTPS público y que TODAS sus IPs resueltas por DNS sean públicas.
pub(super) fn validate_public_https_webhook_with_dns(raw: &str) -> bool {
    let Some((host, port)) = parse_public_https_webhook(raw) else {
        return false;
    };
    let Ok(addrs) = (host.as_str(), port).to_socket_addrs() else {
        return false;
    };
    let mut saw_any = false;
    for sock in addrs {
        saw_any = true;
        if is_non_public_ip(sock.ip()) {
            return false;
        }
    }
    saw_any
}

impl Remote {
    /// Despacha una llamada a la API `/v1/*` (tanto directa como desencapsulada desde `/v1/mesh`).
    pub(super) async fn dispatch_api(
        &self,
        method: Method,
        path: &str,
        query: &str,
        token: Option<&str>,
        body_value: Option<Value>,
        client_etag: Option<&str>,
        peer_ip: IpAddr,
    ) -> Response<Full<Bytes>> {
        if method == Method::GET {
            if let Some(resp) = self.dispatch_get(path, query, token, client_etag).await {
                return resp;
            }
            return reply(StatusCode::NOT_FOUND, Value::Null);
        }
        if method != Method::POST {
            return reply(StatusCode::NOT_FOUND, Value::Null);
        }
        let Some(value) = body_value else {
            return reply(StatusCode::BAD_REQUEST, Value::Null);
        };
        if path == "/v1/assistant" {
            // The pairing and trust checks are the same over LAN and encrypted mesh.
            // Do not hold the device lock while waiting for the workspace.
            let (send, receive) = tokio::sync::oneshot::channel();
            {
                let mut state = self.lock_state();
                let Some(caller) = device(&state, token) else {
                    return reply(StatusCode::UNAUTHORIZED, Value::Null);
                };
                if !caller.trusted {
                    return reply(StatusCode::FORBIDDEN, Value::Null);
                }
                let device = caller.id;
                if value.to_string().len() > 2048
                    || !matches!(value["op"].as_str(), Some("catalog" | "preview" | "save" | "remove"))
                {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                }
                if state.actions.len() >= 48 {
                    return reply(StatusCode::TOO_MANY_REQUESTS, Value::Null);
                }
                state.actions.push_front(Action::Assistant { device, request: value, respond: send });
                state.notify_action();
            }
            return match tokio::time::timeout(Duration::from_secs(3), receive).await {
                Ok(Ok(Ok(result))) => reply(StatusCode::OK, result),
                Ok(Ok(Err(message))) => reply(StatusCode::CONFLICT, json!({"error":message})),
                _ => reply(StatusCode::SERVICE_UNAVAILABLE, Value::Null),
            };
        }
        if path == "/v1/sync/push" {
            return self.handle_sync_push(token, value).await;
        }
        if path == "/v1/peers/dispatch" {
            return self.handle_peers_dispatch(token, value).await;
        }
        if path == "/v1/push/register" {
            return self.handle_push_register(token, value).await;
        }
        let mut state = self.lock_state();
        if path == "/v1/pair" {
            return pair(&mut state, &value, peer_ip);
        }
        if path == "/v1/peer-link/exchange" {
            return exchange_peer_link_inbound(&mut state, &value, peer_ip);
        }
        let Some(caller) = device(&state, token).cloned() else {
            return reply(
                StatusCode::UNAUTHORIZED,
                json!({"error":"emparejamiento requerido"}),
            );
        };
        let device_id = caller.id;
        match path {
            "/v1/upload" => {
                let raw_name = value
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("archivo.bin")
                    .trim();
                let raw_b64 = value
                    .get("data_b64")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if raw_b64.is_empty() || raw_b64.len() > 11_500_000 {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"archivo inválido o demasiado grande"}));
                }
                let Ok(bytes) = base64::Engine::decode(
                    &base64::engine::general_purpose::STANDARD,
                    raw_b64,
                ) else {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"base64 inválido"}));
                };
                if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
                    return reply(StatusCode::PAYLOAD_TOO_LARGE, json!({"error":"máximo 8 MB por archivo"}));
                }
                let leaf = raw_name
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or("archivo.bin");
                let clean: String = leaf
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                    .take(80)
                    .collect();
                let clean = clean.trim_start_matches('.').to_string();
                let clean = if clean.is_empty() { "archivo.bin".to_string() } else { clean };
                let dir = app_data_dir().join("attachments");
                if std::fs::create_dir_all(&dir).is_err() {
                    return reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":"no se pudo crear carpeta"}));
                }
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let dest = dir.join(format!("mobile-{ts}-{clean}"));
                if std::fs::write(&dest, &bytes).is_err() {
                    return reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":"no se pudo guardar archivo"}));
                }
                let saved = std::fs::canonicalize(&dest).unwrap_or(dest);
                audit(Some(device_id), "upload", None);
                reply(
                    StatusCode::OK,
                    json!({
                        "ok": true,
                        "path": saved.to_string_lossy(),
                        "name": clean,
                        "size": bytes.len(),
                    }),
                )
            }
            "/v1/prompt" => {
                let Some(prompt) = serde_json::from_value::<Prompt>(value)
                    .ok()
                    .and_then(|prompt| sanitize_prompt(prompt, &caller))
                else {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                };
                if state.recent.contains(&prompt.id)
                    || state
                        .actions
                        .iter()
                        .any(|a| matches!(a, Action::Prompt(existing) if existing.id == prompt.id))
                {
                    return reply(StatusCode::ACCEPTED, json!({"id":prompt.id}));
                }
                if state.actions.len() >= 48 {
                    return reply(StatusCode::TOO_MANY_REQUESTS, json!({"error":"cola llena"}));
                }
                let mut pending = state
                    .actions
                    .iter()
                    .filter_map(|action| match action {
                        Action::Prompt(p) => Some(p),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                pending.push(&prompt);
                if store("remote_inbox.json", &pending).is_err() {
                    return reply(
                        StatusCode::SERVICE_UNAVAILABLE,
                        json!({"error":"no se pudo guardar"}),
                    );
                }
                let id = prompt.id;
                state.actions.push_back(Action::Prompt(prompt));
                state.notify_action();
                audit(Some(device_id), "prompt", Some(id));
                reply(StatusCode::ACCEPTED, json!({"id":id}))
            }
            "/v1/steer" => {
                let Some(thread) = value
                    .get("thread")
                    .and_then(Value::as_str)
                    .and_then(AgentId::from_uuid_str)
                else {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                };
                let text = value
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_string();
                if text.is_empty() || text.len() > 4_000 {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                }
                if state.actions.len() >= 48 {
                    return reply(StatusCode::TOO_MANY_REQUESTS, json!({"error":"cola llena"}));
                }
                let _ = crate::coordination::send_peer_message(
                    "user",
                    &thread.to_string(),
                    "steer",
                    &text,
                );
                state.actions.push_front(Action::Steer { thread, text });
                state.notify_action();
                audit(Some(device_id), "steer", Some(thread));
                reply(StatusCode::ACCEPTED, json!({"ok":true}))
            }
            "/v1/peer-link/propose" => {
                let secret = value.get("secret").and_then(Value::as_str).map(str::trim).unwrap_or_default();
                let raw_peer_url = value.get("peer_url").and_then(Value::as_str).unwrap_or_default();
                let Some(peer_url) = crate::remote_client::normalize_origin(raw_peer_url) else {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"Dirección de equipo remoto no válida."}));
                };
                if secret.len() < 24 || secret.len() > 160 {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"Secreto de enlace no válido."}));
                }
                let peer_host = value
                    .get("peer_host")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Otra PC")
                    .chars()
                    .take(60)
                    .collect::<String>();
                let trusted = caller.trusted
                    && value.get("trusted").and_then(Value::as_bool).unwrap_or(false);
                let now = Instant::now();
                state.peer_links.retain(|l| l.until > now && !ct_eq(&l.secret, secret));
                if state.peer_links.len() >= 8 {
                    state.peer_links.remove(0);
                }
                state.peer_links.push(PendingPeerLink {
                    secret: secret.to_string(),
                    peer_url,
                    peer_host,
                    requested_by: caller.label.clone(),
                    trusted,
                    accepted: false,
                    until: now + Duration::from_secs(300),
                });
                audit(Some(device_id), "peer_link_proposed", None);
                reply(StatusCode::ACCEPTED, json!({"ok":true}))
            }
            "/v1/stop" => {
                let Some(thread) = value
                    .get("thread")
                    .and_then(Value::as_str)
                    .and_then(AgentId::from_uuid_str)
                else {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                };
                if state.actions.len() >= 48 {
                    return reply(StatusCode::TOO_MANY_REQUESTS, Value::Null);
                }
                state.actions.push_front(Action::Stop(thread));
                state.notify_action();
                audit(Some(device_id), "stop", Some(thread));
                reply(StatusCode::ACCEPTED, Value::Null)
            }
            "/v1/thread/config" => {
                let Some(thread) = value
                    .get("thread")
                    .and_then(Value::as_str)
                    .and_then(AgentId::from_uuid_str)
                else {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"thread inválido"}));
                };
                let model = value
                    .get("model")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.len() <= 160)
                    .map(str::to_string);
                let effort = value
                    .get("effort")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| {
                        matches!(
                            s.to_ascii_lowercase().as_str(),
                            "auto" | "low" | "medium" | "high" | "xhigh" | "max"
                        )
                    })
                    .map(|s| s.to_ascii_lowercase());
                let profile = if caller.trusted {
                    value
                        .get("profile")
                        .and_then(Value::as_str)
                        .and_then(|raw| match raw.trim() {
                            "SafeReadOnly" | "read_only" => {
                                Some(orchestrator_core::PermissionProfile::SafeReadOnly)
                            }
                            "AcceptEdits" | "accept_edits" => {
                                Some(orchestrator_core::PermissionProfile::AcceptEdits)
                            }
                            "FullAutoBypass" | "full_access" => {
                                Some(orchestrator_core::PermissionProfile::FullAutoBypass)
                            }
                            _ => None,
                        })
                } else {
                    None
                };
                if model.is_none() && effort.is_none() && profile.is_none() {
                    return reply(StatusCode::OK, json!({"ok":true,"ignored":true}));
                }
                if state.actions.len() >= 48 {
                    return reply(StatusCode::TOO_MANY_REQUESTS, json!({"error":"cola llena"}));
                }
                state.actions.push_front(Action::ThreadConfig {
                    thread,
                    model,
                    effort,
                    profile,
                });
                state.notify_action();
                audit(Some(device_id), "thread_config", Some(thread));
                reply(StatusCode::OK, json!({"ok":true}))
            }
            "/v1/space" => {
                let space_id = value.get("space_id").and_then(Value::as_u64);
                let mode = value
                    .get("mode")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.chars().take(32).collect::<String>());
                if space_id.is_none() && mode.is_none() {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"space_id o mode requerido"}));
                }
                if state.actions.len() >= 48 {
                    return reply(StatusCode::TOO_MANY_REQUESTS, json!({"error":"cola llena"}));
                }
                state.actions.push_front(Action::SwitchSpace { space_id, mode });
                state.notify_action();
                audit(Some(device_id), "switch_space", None);
                reply(StatusCode::OK, json!({"ok":true}))
            }
            "/v1/device/request" => {
                let title = value
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .chars()
                    .take(120)
                    .collect::<String>();
                if title.is_empty() {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"title requerido"}));
                }
                let kind = value.get("kind").and_then(Value::as_str).unwrap_or("approve").chars().take(32).collect();
                let body_txt = value.get("body").and_then(Value::as_str).unwrap_or_default().chars().take(2_000).collect();
                let options = value
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).take(4).map(|s| s.chars().take(40).collect()).collect())
                    .unwrap_or_default();
                let req = DeviceRequest {
                    id: AgentId::new().to_string(),
                    kind,
                    title,
                    body: body_txt,
                    options,
                    created_at: chrono::Utc::now().timestamp(),
                };
                let req_id = req.id.clone();
                if state.device_requests.len() >= 24 {
                    state.device_requests.pop_front();
                }
                state.device_requests.push_back(req.clone());
                let notify = std::sync::Arc::clone(&state.event_notify);
                drop(state);
                notify.notify_waiters();
                crate::relay_bridge::notify_mobile_push(&req.title, &req.body, &req.kind);
                audit(Some(device_id), "device_request", None);
                reply(StatusCode::ACCEPTED, json!({"ok":true,"id":req_id}))
            }
            "/v1/logout" => {
                let dev_str = device_id.to_string();
                state.devices.retain(|d| d.id != device_id);
                let _ = store("remote_devices.json", &state.devices);
                let mut regs: Vec<Value> =
                    super::types::load::<Vec<Value>>("remote_push_tokens.json").unwrap_or_default();
                let before = regs.len();
                regs.retain(|r| r.get("device_id").and_then(Value::as_str) != Some(dev_str.as_str()));
                if regs.len() != before {
                    let _ = store("remote_push_tokens.json", &regs);
                }
                audit(Some(device_id), "logout", None);
                reply(StatusCode::OK, json!({"ok":true}))
            }
            "/v1/approvals/decide" => {
                if !caller.trusted {
                    return reply(
                        StatusCode::FORBIDDEN,
                        json!({"error":"solo dispositivos de confianza pueden decidir aprobaciones"}),
                    );
                }
                let req_id = value
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_string();
                let raw_dec = value
                    .get("decision")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let Some(decision) = crate::approvals::ApprovalDecision::parse(raw_dec) else {
                    return reply(
                        StatusCode::BAD_REQUEST,
                        json!({"error":"decision inválida (usa allow_once, allow_session o deny)"}),
                    );
                };
                if matches!(
                    decision,
                    crate::approvals::ApprovalDecision::AllowForever
                        | crate::approvals::ApprovalDecision::AllowAllForever
                ) {
                    return reply(
                        StatusCode::FORBIDDEN,
                        json!({"error":"aprobaciones permanentes solo permitidas localmente en el PC"}),
                    );
                }
                if req_id.is_empty() {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"id requerido"}));
                }
                let by = format!("{} (remoto)", caller.label);
                drop(state);
                match crate::approvals::decide_approval(&req_id, decision, &by) {
                    Ok(updated) => {
                        audit(Some(device_id), "approval_decide", None);
                        reply(StatusCode::OK, json!({"ok":true,"approval":updated}))
                    }
                    Err(e) => reply(StatusCode::NOT_FOUND, json!({"error":e})),
                }
            }
            "/v1/device/respond" => {
                let req_id = value.get("request_id").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
                if req_id.is_empty() {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"request_id requerido"}));
                }
                let approved = value.get("approved").and_then(Value::as_bool).unwrap_or(true);
                let text = value.get("text").and_then(Value::as_str).unwrap_or_default().chars().take(8_000).collect();
                state.device_requests.retain(|r| r.id != req_id);
                if state.device_responses.len() >= 32 {
                    state.device_responses.pop_front();
                }
                state.device_responses.push_back(DeviceResponse {
                    request_id: req_id.clone(),
                    device_label: caller.label.clone(),
                    approved,
                    text,
                    responded_at: chrono::Utc::now().timestamp(),
                });
                let notify = std::sync::Arc::clone(&state.event_notify);
                drop(state);
                notify.notify_waiters();
                audit(Some(device_id), "device_respond", None);
                reply(StatusCode::OK, json!({"ok":true,"request_id":req_id}))
            }
            _ => reply(StatusCode::NOT_FOUND, Value::Null),
        }
    }

    async fn handle_push_register(&self, token: Option<&str>, value: Value) -> Response<Full<Bytes>> {
        let caller = {
            let state = self.lock_state();
            match device(&state, token) {
                Some(d) => d.clone(),
                None => {
                    return reply(
                        StatusCode::UNAUTHORIZED,
                        json!({"error":"emparejamiento requerido"}),
                    );
                }
            }
        };
        if !caller.trusted {
            return reply(
                StatusCode::FORBIDDEN,
                json!({"error":"solo dispositivos de confianza pueden registrar notificaciones push"}),
            );
        }
        let platform = value
            .get("platform")
            .and_then(Value::as_str)
            .unwrap_or("mobile")
            .chars()
            .take(24)
            .collect::<String>();
        let push_token = value
            .get("push_token")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .chars()
            .take(512)
            .collect::<String>();
        let raw_webhook = value
            .get("webhook_url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .chars()
            .take(512)
            .collect::<String>();
        let webhook_url = if raw_webhook.is_empty() {
            String::new()
        } else {
            let check_url = raw_webhook.clone();
            let valid_hook = tokio::task::spawn_blocking(move || {
                validate_public_https_webhook_with_dns(&check_url)
            })
            .await
            .unwrap_or(false);
            if !valid_hook {
                return reply(
                    StatusCode::BAD_REQUEST,
                    json!({"error":"webhook_url debe ser HTTPS público con DNS resuelto a IP pública"}),
                );
            }
            raw_webhook
        };
        let device_id = caller.id;
        let dev_str = device_id.to_string();
        let mut regs: Vec<Value> =
            super::types::load::<Vec<Value>>("remote_push_tokens.json").unwrap_or_default();
        regs.retain(|r| r.get("device_id").and_then(Value::as_str) != Some(dev_str.as_str()));
        regs.push(json!({
            "device_id": dev_str,
            "label": caller.label,
            "platform": platform,
            "push_token": push_token,
            "webhook_url": webhook_url,
            "updated_at_utc": chrono::Utc::now().timestamp(),
        }));
        let _ = store("remote_push_tokens.json", &regs);
        crate::relay_bridge::forward_push_registration(
            &device_id.to_string(),
            &platform,
            &push_token,
            &webhook_url,
        );
        audit(Some(device_id), "push_register", None);
        reply(StatusCode::OK, json!({"ok":true}))
    }

    async fn handle_sync_push(&self, token: Option<&str>, value: Value) -> Response<Full<Bytes>> {
        let caller = {
            let state = self.lock_state();
            match device(&state, token) {
                Some(d) => d.clone(),
                None => return reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})),
            }
        };
        if !caller.trusted {
            return reply(
                StatusCode::FORBIDDEN,
                json!({"error":"solo dispositivos de confianza pueden sincronizar hilos"}),
            );
        }
        let caller_id = caller.id.to_string();
        let Some(mut threads) = value
            .get("threads")
            .cloned()
            .and_then(|v| serde_json::from_value::<Vec<crate::workspace_state::SavedThread>>(v).ok())
        else {
            return reply(StatusCode::BAD_REQUEST, json!({"error":"threads inválidos"}));
        };
        // Defensa en profundidad: ningún espejo remoto puede inyectar perfiles de permisos ni reglas fijadas.
        for t in &mut threads {
            t.permission_profile = None;
            t.pinned_rules.clear();
        }
        let res = tokio::task::spawn_blocking(move || {
            crate::workspace_state::save_peer_mirror_in(&app_data_dir(), &caller_id, &threads)
        })
        .await;
        match res {
            Ok(Ok(stored)) => reply(
                StatusCode::OK,
                json!({"ok":true,"stored_threads":stored,"ts":chrono::Utc::now().timestamp()}),
            ),
            Ok(Err(e)) => reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":e})),
            Err(e) => reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":e.to_string()})),
        }
    }

    async fn handle_peers_dispatch(&self, token: Option<&str>, value: Value) -> Response<Full<Bytes>> {
        let caller = {
            let state = self.lock_state();
            match device(&state, token) {
                Some(d) => d.clone(),
                None => {
                    return reply(
                        StatusCode::UNAUTHORIZED,
                        json!({"error":"emparejamiento requerido"}),
                    );
                }
            }
        };
        if !caller.trusted {
            return reply(
                StatusCode::FORBIDDEN,
                json!({"error":"solo dispositivos de confianza pueden despachar tareas a otros equipos"}),
            );
        }
        let peer_id = value.get("peer_id").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let text = value.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let project = value.get("project").and_then(Value::as_str).map(str::to_string);
        if peer_id.is_empty() || text.is_empty() {
            return reply(StatusCode::BAD_REQUEST, json!({"error":"peer_id y text requeridos"}));
        }
        let peers = crate::remote_client::load_peers();
        let Some(peer) = peers.into_iter().find(|p| p.id == peer_id || p.label == peer_id) else {
            return reply(StatusCode::NOT_FOUND, json!({"error":"equipo no encontrado"}));
        };
        let thread = AgentId::new();
        match tokio::task::spawn_blocking(move || {
            crate::remote_client::send_prompt(&peer, thread, &text, project.as_deref(), None)
        })
        .await
        {
            Ok(Ok(id)) => reply(StatusCode::ACCEPTED, json!({"ok":true,"id":id})),
            Ok(Err(e)) => reply(StatusCode::BAD_GATEWAY, json!({"error":e})),
            Err(e) => reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":e.to_string()})),
        }
    }
}
